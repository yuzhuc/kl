using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Threading.Channels;

namespace Kl.Client;

public sealed record TurnOutcome(string Status, string Text);

/// <summary>
/// Owns one core session and serializes turn events. Events are delivered to a
/// presenter so clients never have to parse JSON-RPC notifications.
/// </summary>
public sealed class KlSessionClient : IAsyncDisposable
{
    private const int SessionBusyCode = -32008;
    private const int ToolOutputLimit = 8 * 1024;

    /// <summary>Matches credential-shaped text so diagnostics can be shown safely.</summary>
    private static readonly Regex SecretPattern = new(
        @"(?i)(?<label>sk-[A-Za-z0-9_\-]{6,}|bearer\s+|api[_-]?key\s*[:=]\s*|token\s*[:=]\s*|secret\s*[:=]\s*|password\s*[:=]\s*)[^\s""',;}\]]+",
        RegexOptions.Compiled);

    private readonly KlClientOptions _clientOptions;
    private readonly KlSessionOptions _sessionOptions;
    private readonly ISessionPresenter _presenter;
    private readonly CancellationTokenSource _shutdown = new();
    private const int EventCapacity = 4096;
    private readonly Channel<JsonElement> _events = Channel.CreateBounded<JsonElement>(
        new BoundedChannelOptions(EventCapacity)
        {
            SingleReader = true,
            FullMode = BoundedChannelFullMode.Wait
        });
    private readonly object _turnCancellationLock = new();
    private readonly object _sequenceLock = new();
    private readonly object _clientLock = new();
    private readonly Dictionary<string, long> _sequenceBySession = new();
    private readonly SemaphoreSlim _reconnectGate = new(1, 1);
    private readonly object _leaseRenewalLock = new();
    private readonly Task _eventLoop;
    private KlCoreClient? _client;
    private TaskCompletionSource<TurnOutcome>? _turnCompletion;
    private CancellationTokenSource? _turnCancellation;
    private CancellationTokenSource? _pumpCancellation;
    private Task? _pumpTask;
    private CancellationTokenSource? _leaseRenewalCancellation;
    private Task? _leaseRenewalTask;
    private string? _currentTurnId;
    private bool _cancelRequested;
    private volatile bool _isWriter;
    private readonly bool _serverMode;

    private KlSessionClient(
        KlCoreClient client,
        KlClientOptions clientOptions,
        KlSessionOptions sessionOptions,
        ISessionPresenter presenter,
        JsonElement session,
        bool serverMode)
    {
        _client = client;
        _clientOptions = clientOptions;
        _sessionOptions = sessionOptions;
        _presenter = presenter;
        _serverMode = serverMode;
        SessionId = session.GetProperty("session_id").GetString() ?? string.Empty;
        Workspace = session.GetProperty("workspace").GetString() ?? string.Empty;
        Provider = session.GetProperty("provider").GetString() ?? string.Empty;
        Model = session.GetProperty("model").GetString() ?? string.Empty;
        MessageCount = session.TryGetProperty("message_count", out var count)
            ? count.GetInt32()
            : 0;
        _isWriter = !serverMode;
        _eventLoop = Task.Run(() => ConsumeEventsAsync(_shutdown.Token));
    }

    public string SessionId { get; }
    public string Workspace { get; }
    public string Provider { get; private set; }
    public string Model { get; private set; }
    public int MessageCount { get; }
    public bool IsWriter => _isWriter;

    /// <summary>Highest event sequence consumed for this session.</summary>
    public long LastSeq
    {
        get
        {
            lock (_sequenceLock)
            {
                return _sequenceBySession.TryGetValue(SessionId, out var seq) ? seq : 0;
            }
        }
    }

    public static async Task<KlSessionClient> StartAsync(
        KlClientOptions clientOptions,
        KlSessionOptions sessionOptions,
        ISessionPresenter presenter,
        CancellationToken cancellationToken = default,
        Action<string>? progress = null)
    {
        // Reuse the catalog path so a stale discovered local pipe can fall back
        // to stdio, while explicit or discovered TCP/TLS endpoints fail visibly.
        progress?.Invoke("connecting");
        var (client, connected) =
            await KlCoreClient.ConnectOrStartWithModeAsync(clientOptions, cancellationToken)
                .ConfigureAwait(false);
        var serverMode = connected;

        KlSessionClient? session = null;
        try
        {
            progress?.Invoke("opening-session");
            JsonElement info;
            if (!string.IsNullOrWhiteSpace(sessionOptions.SessionId))
            {
                info = await client.ResumeSessionAsync(sessionOptions.SessionId, cancellationToken)
                    .ConfigureAwait(false);
            }
            else
            {
                var workspace = Path.GetFullPath(
                    sessionOptions.Workspace ?? Directory.GetCurrentDirectory());
                info = await client.CreateSessionAsync(
                    workspace,
                    sessionOptions.Provider,
                    sessionOptions.Model,
                    cancellationToken).ConfigureAwait(false);
            }

            session = new KlSessionClient(
                client,
                clientOptions,
                sessionOptions,
                presenter,
                info,
                serverMode);

            if (serverMode)
            {
                var attach = await session.AttachAndLeaseAsync(client, null, cancellationToken)
                    .ConfigureAwait(false);
                if (sessionOptions.SkipInitialReplay)
                {
                    session.SetLastSeq(attach);
                }
                else
                {
                    await session.EnqueueReplayAsync(attach, cancellationToken).ConfigureAwait(false);
                }
            }

            session.StartPump(client);
            progress?.Invoke("session-ready");
            return session;
        }
        catch
        {
            if (session is not null)
            {
                await session.DisposeAsync().ConfigureAwait(false);
            }
            else
            {
                await client.DisposeAsync().ConfigureAwait(false);
            }
            throw;
        }
    }

    /// <summary>
    /// Reconnects to the local server, re-attaches the current session, replays
    /// everything after <see cref="LastSeq"/> and takes the write lease again.
    /// A failed reconnect keeps the session id so the caller can retry.
    /// </summary>
    public async Task ReconnectAsync(CancellationToken cancellationToken = default)
    {
        if (!_serverMode)
        {
            throw new NotSupportedException("reconnect requires the local server transport");
        }

        await _reconnectGate.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            _isWriter = false;
            await StopLeaseRenewalAsync().ConfigureAwait(false);
            KlCoreClient? previous;
            lock (_clientLock)
            {
                previous = _client;
                _client = null;
            }
            await StopPumpAsync().ConfigureAwait(false);
            if (previous is not null)
            {
                await previous.DisposeAsync().ConfigureAwait(false);
            }

            // A turn that ran on the dropped connection cannot be resumed.
            _turnCompletion?.TrySetResult(
                new TurnOutcome("failed", "connection replaced by reconnect"));

            KlCoreClient next;
            try
            {
                next = await KlCoreClient.ConnectAsync(_clientOptions, cancellationToken)
                    .ConfigureAwait(false);
            }
            catch (Exception error) when (error is not OperationCanceledException)
            {
                throw new InvalidOperationException(
                    $"reconnect failed for session {SessionId}: {error.Message}",
                    error);
            }

            try
            {
                // The core keeps live sessions in memory only. After a core
                // restart the session has to be loaded from disk again or the
                // next turn.start fails with SESSION_NOT_FOUND (BUG-2).
                // resume is idempotent and emits no events, so replay
                // de-duplication by LastSeq is unaffected.
                await next.ResumeSessionAsync(SessionId, cancellationToken)
                    .ConfigureAwait(false);
                var attach = await AttachAndLeaseAsync(next, LastSeq, cancellationToken)
                    .ConfigureAwait(false);
                lock (_clientLock)
                {
                    _client = next;
                }
                await EnqueueReplayAsync(attach, cancellationToken).ConfigureAwait(false);
                StartPump(next);
            }
            catch (Exception error) when (error is not OperationCanceledException)
            {
                await next.DisposeAsync().ConfigureAwait(false);
                throw new InvalidOperationException(
                    $"reconnect failed for session {SessionId}: {error.Message}",
                    error);
            }
        }
        finally
        {
            _reconnectGate.Release();
        }
    }

    /// <summary>
    /// Applies the agent preset and quality mode used by the next turn.
    /// Empty or null values fall back to the Core defaults.
    /// </summary>
    public void SetTurnPreferences(string? agent, string? quality)
    {
        _sessionOptions.Agent = string.IsNullOrWhiteSpace(agent) ? null : agent;
        _sessionOptions.Quality = string.IsNullOrWhiteSpace(quality) ? null : quality;
    }

    /// <summary>
    /// Switches the provider/model used by the next turn. Core applies the
    /// override when the turn starts and stores it on the session.
    /// </summary>
    public void SetTurnModel(string? provider, string? model)
    {
        _sessionOptions.Provider = string.IsNullOrWhiteSpace(provider) ? null : provider;
        _sessionOptions.Model = string.IsNullOrWhiteSpace(model) ? null : model;
    }

    /// <summary>Overrides the model's reasoning effort for the next turn.</summary>
    public void SetTurnReasoningEffort(string? effort) =>
        _sessionOptions.ReasoningEffort = string.IsNullOrWhiteSpace(effort) ? null : effort;

    public Task<JsonElement> HistoryAsync(
        int limit = 20,
        CancellationToken cancellationToken = default) =>
        Client.SessionHistoryAsync(SessionId, limit, cancellationToken);

    public Task<JsonElement> RequestAsync(
        string method,
        object? parameters,
        CancellationToken cancellationToken = default) =>
        Client.RequestAsync(method, parameters, cancellationToken);

    public Task<JsonElement> ListSessionsAsync(CancellationToken cancellationToken = default) =>
        Client.ListSessionsAsync(cancellationToken);

    /// <summary>Stops the shared local core; other clients reconnect on demand.</summary>
    public Task<JsonElement> ShutdownCoreAsync(CancellationToken cancellationToken = default) =>
        Client.RequestAsync(Protocol.Shutdown, null, cancellationToken);

    public async Task<string> ForkAsync(
        CancellationToken cancellationToken = default)
    {
        var result = await Client.ForkSessionAsync(SessionId, cancellationToken)
            .ConfigureAwait(false);
        return result.TryGetProperty("session_id", out var id)
            && id.ValueKind == JsonValueKind.String
            ? id.GetString() ?? string.Empty
            : throw new JsonRpcException(-32603, "session.fork returned no session_id");
    }

    public Task<JsonElement> ListMemoryAsync(
        string? scope = null,
        CancellationToken cancellationToken = default) =>
        Client.ListMemoryAsync(SessionId, scope, cancellationToken);

    public Task<JsonElement> ReadMemoryAsync(
        string name,
        string? scope = null,
        CancellationToken cancellationToken = default) =>
        Client.ReadMemoryAsync(name, SessionId, scope, cancellationToken);

    public Task<JsonElement> WriteMemoryAsync(
        string name,
        string content,
        string? scope = null,
        CancellationToken cancellationToken = default) =>
        Client.WriteMemoryAsync(name, content, SessionId, scope, cancellationToken);

    public Task<JsonElement> DeleteMemoryAsync(
        string name,
        string? scope = null,
        CancellationToken cancellationToken = default) =>
        Client.DeleteMemoryAsync(name, SessionId, scope, cancellationToken);

    public async Task<TurnOutcome> RunTurnAsync(
        string prompt,
        CancellationToken cancellationToken = default,
        long? rewindFromSeq = null)
    {
        var client = await EnsureWriterAsync(cancellationToken).ConfigureAwait(false);
        var completion = new TaskCompletionSource<TurnOutcome>(
            TaskCreationOptions.RunContinuationsAsynchronously);
        var turnCancellation = new CancellationTokenSource();
        lock (_turnCancellationLock)
        {
            _turnCancellation = turnCancellation;
        }
        _turnCompletion = completion;
        try
        {
            var start = await client.StartTurnAsync(
                SessionId,
                prompt,
                _sessionOptions.Provider,
                _sessionOptions.Model,
                _sessionOptions.Quality,
                _sessionOptions.Agent,
                cancellationToken,
                rewindFromSeq,
                _sessionOptions.ReasoningEffort).ConfigureAwait(false);
            _currentTurnId = start.GetProperty("turn_id").GetString();
            if (start.TryGetProperty("provider", out var providerValue)
                && providerValue.GetString() is { Length: > 0 } resolvedProvider)
            {
                Provider = resolvedProvider;
            }

            if (start.TryGetProperty("model", out var modelValue)
                && modelValue.GetString() is { Length: > 0 } resolvedModel)
            {
                Model = resolvedModel;
            }
            if (_cancelRequested)
            {
                _cancelRequested = false;
                await CancelAsync(cancellationToken).ConfigureAwait(false);
            }
            return await completion.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
        finally
        {
            lock (_turnCancellationLock)
            {
                if (ReferenceEquals(_turnCancellation, turnCancellation))
                {
                    _turnCancellation = null;
                }
            }
            turnCancellation.Dispose();
            _currentTurnId = null;
            _turnCompletion = null;
        }
    }

    public async Task CancelAsync(CancellationToken cancellationToken = default)
    {
        var client = await EnsureWriterAsync(cancellationToken).ConfigureAwait(false);
        CancellationTokenSource? turnCancellation;
        lock (_turnCancellationLock)
        {
            turnCancellation = _turnCancellation;
        }
        turnCancellation?.Cancel();

        var turnId = _currentTurnId;
        if (turnId is null)
        {
            _cancelRequested = true;
            return;
        }

        try
        {
            await client.CancelTurnAsync(SessionId, turnId, cancellationToken)
                .ConfigureAwait(false);
        }
        catch (Exception error)
            when (error is JsonRpcException or IOException or InvalidOperationException)
        {
            await _presenter.OnEventAsync(
                new SessionEvent(
                    SessionEventKind.Error,
                    Text: $"cancel failed: {error.Message}"),
                CancellationToken.None).ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Tries to take the write lease again, so a read-only observer can become
    /// the writer once the previous lease holder lets go.
    /// </summary>
    public async Task<bool> TryTakeWriteLeaseAsync(CancellationToken cancellationToken = default)
    {
        try
        {
            return await TryAcquireLeaseAsync(Client, cancellationToken).ConfigureAwait(false);
        }
        catch (Exception error) when (error is not OperationCanceledException)
        {
            return false;
        }
    }

    private KlCoreClient Client
    {
        get
        {
            lock (_clientLock)
            {
                return _client
                    ?? throw new InvalidOperationException(
                        $"session {SessionId} is disconnected; call ReconnectAsync to restore it");
            }
        }
    }

    /// <summary>
    /// Takes the write lease for turn traffic, or reports a read-only observer
    /// without sending an RPC that the server will reject.
    /// </summary>
    /// <summary>
    /// Attaches to the session, then takes the write lease. The server only
    /// forwards events for attached sessions and only accepts turn traffic
    /// from the lease holder.
    /// </summary>
    private async Task<JsonElement> AttachAndLeaseAsync(
        KlCoreClient client,
        long? afterSeq,
        CancellationToken cancellationToken)
    {
        var attach = await client.AttachSessionAsync(SessionId, afterSeq, cancellationToken)
            .ConfigureAwait(false);
        await TryAcquireLeaseAsync(client, cancellationToken).ConfigureAwait(false);
        return attach;
    }

    private async Task<KlCoreClient> EnsureWriterAsync(
        CancellationToken cancellationToken)
    {
        var client = Client;
        if (!await TryAcquireLeaseAsync(client, cancellationToken).ConfigureAwait(false))
        {
            throw new InvalidOperationException(
                $"session {SessionId} is read-only: another client holds the write lease");
        }
        return client;
    }

    private async Task<bool> TryAcquireLeaseAsync(
        KlCoreClient client,
        CancellationToken cancellationToken)
    {
        if (!_serverMode)
        {
            _isWriter = true;
            return true;
        }

        try
        {
            await client.LeaseSessionAsync(SessionId, null, cancellationToken)
                .ConfigureAwait(false);
            _isWriter = true;
            await StartLeaseRenewalAsync(client).ConfigureAwait(false);
            return true;
        }
        catch (JsonRpcException error) when (error.Code == SessionBusyCode)
        {
            _isWriter = false;
            await StopLeaseRenewalAsync().ConfigureAwait(false);
            return false;
        }
    }

    private async Task StartLeaseRenewalAsync(KlCoreClient client)
    {
        await StopLeaseRenewalAsync().ConfigureAwait(false);
        var cancellation = new CancellationTokenSource();
        lock (_leaseRenewalLock)
        {
            _leaseRenewalCancellation = cancellation;
            _leaseRenewalTask = Task.Run(() => RenewLeaseAsync(client, cancellation.Token));
        }
    }

    private async Task StopLeaseRenewalAsync()
    {
        CancellationTokenSource? cancellation;
        Task? task;
        lock (_leaseRenewalLock)
        {
            cancellation = _leaseRenewalCancellation;
            task = _leaseRenewalTask;
            _leaseRenewalCancellation = null;
            _leaseRenewalTask = null;
        }
        if (cancellation is null || task is null)
        {
            return;
        }

        await cancellation.CancelAsync().ConfigureAwait(false);
        try
        {
            await task.ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            // Normal shutdown.
        }
        cancellation.Dispose();
    }

    private async Task RenewLeaseAsync(KlCoreClient client, CancellationToken cancellationToken)
    {
        using var timer = new PeriodicTimer(_sessionOptions.LeaseRenewalInterval);
        try
        {
            while (await timer.WaitForNextTickAsync(cancellationToken).ConfigureAwait(false))
            {
                try
                {
                    await client.LeaseSessionAsync(SessionId, null, cancellationToken)
                        .ConfigureAwait(false);
                }
                catch (JsonRpcException error) when (error.Code == SessionBusyCode)
                {
                    _isWriter = false;
                    return;
                }
                catch (Exception error)
                    when (error is IOException or InvalidOperationException or ObjectDisposedException)
                {
                    return;
                }
            }
        }
        catch (OperationCanceledException)
        {
            // Normal shutdown or reconnect.
        }
    }

    private void StartPump(KlCoreClient client)
    {
        var cancellation = new CancellationTokenSource();
        _pumpCancellation = cancellation;
        _pumpTask = Task.Run(() => PumpAsync(client, cancellation.Token));
    }

    private async Task StopPumpAsync()
    {
        var cancellation = _pumpCancellation;
        var task = _pumpTask;
        _pumpCancellation = null;
        _pumpTask = null;
        if (cancellation is null || task is null)
        {
            return;
        }

        await cancellation.CancelAsync().ConfigureAwait(false);
        try
        {
            await task.ConfigureAwait(false);
        }
        catch (Exception)
        {
            // A dropped connection faults the pump. Teardown must clean up
            // instead of surfacing that failure to Dispose/Reconnect callers
            // (BUG-1).
        }
        cancellation.Dispose();
    }

    private async Task PumpAsync(KlCoreClient client, CancellationToken cancellationToken)
    {
        Exception? closedError = null;
        try
        {
            await foreach (var message in client.Notifications.ReadAllAsync(cancellationToken))
            {
                if (message.TryGetProperty("params", out var parameters))
                {
                    await _events.Writer.WriteAsync(parameters, cancellationToken).ConfigureAwait(false);
                }
            }
        }
        catch (OperationCanceledException)
        {
            // Replaced by a newer connection.
        }
        catch (Exception error) when (error is IOException or JsonRpcException or ChannelClosedException)
        {
            // The transport reports a dropped connection by faulting the
            // notification channel. That is an expected disconnect, not a
            // reason to fault the pump task.
            closedError = error;
        }
        finally
        {
            if (!cancellationToken.IsCancellationRequested)
            {
                // The connection dropped on its own. A running turn cannot
                // finish, so it fails instead of hanging.
                lock (_clientLock)
                {
                    if (ReferenceEquals(_client, client))
                    {
                        _client = null;
                    }
                }
                _turnCompletion?.TrySetResult(
                    new TurnOutcome("failed", "core connection closed"));
                await NotifyConnectionClosedAsync(closedError).ConfigureAwait(false);
            }
        }
    }

    /// <summary>
    /// Tells the presenter that the core connection is gone. The detail comes
    /// from the transport's last stderr summary and is redacted so credentials
    /// never reach the UI.
    /// </summary>
    private async Task NotifyConnectionClosedAsync(Exception? error)
    {
        var text = "core connection closed";
        var detail = error?.Message;
        if (!string.IsNullOrWhiteSpace(detail))
        {
            detail = RedactSecrets(detail);
            const int limit = 500;
            if (detail.Length > limit)
            {
                detail = detail[..limit] + "...";
            }
            text += $": {detail}";
        }

        try
        {
            await _presenter.OnEventAsync(
                new SessionEvent(SessionEventKind.Error, Text: text, ConnectionLost: true),
                CancellationToken.None).ConfigureAwait(false);
        }
        catch (Exception)
        {
            // A presenter failure must not fault the connection pump.
        }
    }

    private static string RedactSecrets(string text) =>
        SecretPattern.Replace(
            text,
            match => match.Groups["label"].Value.StartsWith(
                "sk-",
                StringComparison.OrdinalIgnoreCase)
                ? "sk-***"
                : match.Groups["label"].Value + "***");

    private async Task ConsumeEventsAsync(CancellationToken cancellationToken)
    {
        try
        {
            await foreach (var parameters in _events.Reader.ReadAllAsync(cancellationToken))
            {
                try
                {
                    await HandleEventAsync(parameters, cancellationToken).ConfigureAwait(false);
                }
                catch (Exception error)
                    when (error is JsonException or InvalidOperationException or KeyNotFoundException)
                {
                    await _presenter.OnEventAsync(
                        new SessionEvent(
                            SessionEventKind.Error,
                            Text: $"bad core event: {error.Message}"),
                        cancellationToken).ConfigureAwait(false);
                }
            }
        }
        catch (OperationCanceledException)
        {
            // Normal shutdown.
        }
        catch (ChannelClosedException)
        {
            // Core exited.
        }
        finally
        {
            _turnCompletion?.TrySetResult(new TurnOutcome("failed", "core connection closed"));
        }
    }

    /// <summary>
    /// Handles one core event. <paramref name="parameters"/> is the
    /// <c>{session_id, seq, event}</c> payload the core uses for both live
    /// notifications and attach replays.
    /// </summary>
    private async Task HandleEventAsync(
        JsonElement parameters,
        CancellationToken cancellationToken)
    {
        if (!parameters.TryGetProperty("event", out var envelope)
            || !envelope.TryGetProperty("type", out var typeElement))
        {
            return;
        }

        var sessionId = GetString(parameters, "session_id");
        var seq = GetLong(parameters, "seq");
        if (seq > 0 && !TryAdvanceSequence(sessionId, seq))
        {
            // Duplicate replay or a stale out-of-order event.
            return;
        }

        var data = envelope.TryGetProperty("data", out var payload) ? payload : default;
        switch (typeElement.GetString())
        {
            case "user.message":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.UserMessage,
                        Text: Sanitize(GetString(data, "text")),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "conversation.rewound":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ConversationRewound,
                        Seq: seq,
                        RewindFromSeq: GetLong(data, "from_seq")),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "turn.started":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.TurnStarted,
                        TurnId: GetString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "turn.delta":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.AssistantDelta,
                        Text: Sanitize(GetString(data, "text")),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "turn.reasoning":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ReasoningDelta,
                        Text: Sanitize(GetString(data, "text")),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "tool.started":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ToolStarted,
                        Name: GetString(data, "name"),
                        Args: Sanitize(GetRaw(data, "args")),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq,
                        CallId: GetNullableString(data, "call_id")),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "tool.output":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ToolOutput,
                        Text: Sanitize(GetString(data, "chunk")),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq,
                        CallId: GetNullableString(data, "call_id")),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "tool.approval.requested":
                await HandleApprovalAsync(data, cancellationToken).ConfigureAwait(false);
                break;
            case "tool.approval.resolved":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ApprovalResolved,
                        ApprovalId: GetNullableString(data, "approval_id"),
                        Decision: GetString(data, "decision"),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq,
                        CallId: GetNullableString(data, "call_id")),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "tool.completed":
                var toolOutput = GetNullableString(data, "output");
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ToolCompleted,
                        Name: GetString(data, "name"),
                        Summary: Sanitize(GetString(data, "summary")),
                        Diff: data.TryGetProperty("diff", out var diff)
                            && diff.ValueKind == JsonValueKind.String
                            ? Sanitize(diff.GetString() ?? string.Empty)
                            : null,
                        Ok: !data.TryGetProperty("ok", out var okElement)
                            || okElement.GetBoolean(),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq,
                        CallId: GetNullableString(data, "call_id"),
                        Output: toolOutput is null ? null : SanitizeToolOutput(toolOutput)),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "sandbox.violation":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.SandboxViolation,
                        Text: Sanitize(GetString(data, "message")),
                        Action: GetString(data, "kind"),
                        Resource: GetString(data, "resource"),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq,
                        CallId: GetNullableString(data, "call_id")),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "audit.recorded" when _sessionOptions.Verbose:
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.AuditRecorded,
                        Text: GetString(data, "record_id"),
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "context.compacted":
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.ContextCompacted,
                        Text: GetString(data, "trigger"),
                        Summary: GetString(data, "summary"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                break;
            case "turn.completed":
                var status = GetString(data, "status");
                var text = GetString(data, "text");
                var inputTokens = GetLong(data, "input_tokens");
                var outputTokens = GetLong(data, "output_tokens");
                double? costUsd = data.TryGetProperty("cost_usd", out var cost)
                    && cost.ValueKind == JsonValueKind.Number
                    && cost.TryGetDouble(out var parsedCost)
                        ? parsedCost
                        : null;
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.TurnCompleted,
                        Text: text,
                        Status: status,
                        TurnId: GetNullableString(data, "turn_id"),
                        InputTokens: inputTokens,
                        OutputTokens: outputTokens,
                        CostUsd: costUsd,
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                _turnCompletion?.TrySetResult(new TurnOutcome(status, text));
                break;
            case "turn.failed":
                var failureText = GetString(data, "message");
                await _presenter.OnEventAsync(
                    new SessionEvent(
                        SessionEventKind.TurnFailed,
                        Text: failureText,
                        TurnId: GetNullableString(data, "turn_id"),
                        Seq: seq),
                    cancellationToken).ConfigureAwait(false);
                _turnCompletion?.TrySetResult(new TurnOutcome("failed", failureText));
                break;
        }
    }

    private async Task HandleApprovalAsync(
        JsonElement data,
        CancellationToken cancellationToken)
    {
        var approvalId = GetString(data, "approval_id");
        var request = new ApprovalRequestEvent(
            approvalId,
            Sanitize(GetString(data, "name")),
            Sanitize(GetString(data, "action")),
            Sanitize(GetString(data, "resource")),
            Sanitize(GetString(data, "reason")),
            Sanitize(GetRaw(data, "args")),
            GetNullableString(data, "call_id"));

        CancellationToken approvalCancellation;
        lock (_turnCancellationLock)
        {
            approvalCancellation = _turnCancellation?.Token ?? CancellationToken.None;
        }

        string decision;
        try
        {
            decision = _presenter is ISessionApprovalDecisionPresenter decisionPresenter
                ? await decisionPresenter.RequestApprovalDecisionAsync(request, approvalCancellation)
                    .ConfigureAwait(false)
                : await _presenter.RequestApprovalAsync(request, approvalCancellation)
                    .ConfigureAwait(false) ? "allow" : "deny";
        }
        catch (OperationCanceledException)
        {
            return;
        }

        if (approvalCancellation.IsCancellationRequested)
        {
            return;
        }

        try
        {
            var client = await EnsureWriterAsync(cancellationToken).ConfigureAwait(false);
            await client.RespondApprovalAsync(
                SessionId,
                approvalId,
                decision,
                cancellationToken).ConfigureAwait(false);
        }
        catch (Exception error)
            when (error is JsonRpcException or IOException or InvalidOperationException)
        {
            await _presenter.OnEventAsync(
                new SessionEvent(
                    SessionEventKind.Error,
                    Text: $"approval response failed: {error.Message}"),
                cancellationToken).ConfigureAwait(false);
        }
    }

    /// <summary>
    /// Accepts an event only when its sequence is newer than the last one seen
    /// for that session, so replays and duplicates are shown once and stale
    /// out-of-order events are dropped.
    /// </summary>
    private bool TryAdvanceSequence(string sessionId, long seq)
    {
        lock (_sequenceLock)
        {
            if (sessionId.Length > 0
                && _sequenceBySession.TryGetValue(sessionId, out var last)
                && seq <= last)
            {
                return false;
            }
            if (sessionId.Length > 0)
            {
                _sequenceBySession[sessionId] = seq;
            }
            return true;
        }
    }

    private void SetLastSeq(JsonElement attach)
    {
        var seq = GetLong(attach, "last_seq");
        lock (_sequenceLock)
        {
            _sequenceBySession[SessionId] = seq;
        }
    }

    /// <summary>
    /// Queues the events the server replayed for this session. They travel
    /// through the same channel as live events so ordering and de-duplication
    /// behave identically.
    /// </summary>
    private async Task EnqueueReplayAsync(
        JsonElement attach,
        CancellationToken cancellationToken)
    {
        if (!attach.TryGetProperty("replay", out var replay)
            || replay.ValueKind != JsonValueKind.Array)
        {
            return;
        }

        foreach (var entry in replay.EnumerateArray())
        {
            await _events.Writer.WriteAsync(entry, cancellationToken).ConfigureAwait(false);
        }
    }

    private static string GetString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString() ?? string.Empty
            : string.Empty;

    private static string GetRaw(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) ? value.GetRawText() : "{}";

    private static long GetLong(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value)
        && value.ValueKind == JsonValueKind.Number
        && value.TryGetInt64(out var parsed)
            ? parsed
            : 0;

    private static string? GetNullableString(JsonElement element, string name) =>
        element.TryGetProperty(name, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString()
            : null;

    /// <summary>
    /// Tool output already arrives capped at 8 KiB from the core; keep that cap
    /// visible to the presenter contract even if a future core sends more.
    /// </summary>
    private static string SanitizeToolOutput(string output) =>
        Sanitize(
            output.Length > ToolOutputLimit
                ? output[..ToolOutputLimit] + "..."
                : output);

    private static string Sanitize(string text)
    {
        if (text.IndexOfAny(['\u001b', '\u0000', '\u0007']) < 0)
        {
            return text;
        }

        var builder = new StringBuilder(text.Length);
        foreach (var character in text)
        {
            if (character is '\n' or '\r' or '\t'
                || (character >= ' ' && character != '\u007f'))
            {
                builder.Append(character);
            }
        }
        return builder.ToString();
    }

    public async ValueTask DisposeAsync()
    {
        lock (_turnCancellationLock)
        {
            _turnCancellation?.Cancel();
        }
        _shutdown.Cancel();
        try
        {
            await StopLeaseRenewalAsync().ConfigureAwait(false);
            await StopPumpAsync().ConfigureAwait(false);
            try
            {
                await _eventLoop.ConfigureAwait(false);
            }
            catch (OperationCanceledException)
            {
                // Normal shutdown.
            }
        }
        finally
        {
            // Disposal must always release the transport and the shutdown
            // token, even when the connection died mid-teardown (BUG-1).
            _events.Writer.TryComplete();
            KlCoreClient? client;
            lock (_clientLock)
            {
                client = _client;
                _client = null;
            }
            try
            {
                if (client is not null)
                {
                    await client.DisposeAsync().ConfigureAwait(false);
                }
            }
            finally
            {
                _shutdown.Dispose();
            }
        }
    }
}
