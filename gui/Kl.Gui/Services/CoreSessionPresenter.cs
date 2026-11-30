using System.Collections.Concurrent;
using System.Threading.Channels;
using Kl.Client;

namespace Kl.Gui.Services;

/// <summary>
/// Bridges the shared <see cref="KlSessionClient"/> presenter callbacks into the
/// GUI. Events are queued on a channel and drained by <see cref="CoreSessionService"/>
/// so the view-model can marshal them onto the UI thread; approval requests keep
/// the core event loop parked until the UI resolves them.
/// </summary>
public sealed class CoreSessionPresenter : ISessionPresenter, ISessionApprovalDecisionPresenter
{
    private const int EventCapacity = 4096;
    private readonly Channel<SessionEvent> _events = Channel.CreateBounded<SessionEvent>(
        new BoundedChannelOptions(EventCapacity)
        {
            SingleReader = true,
            SingleWriter = false,
            FullMode = BoundedChannelFullMode.Wait,
            AllowSynchronousContinuations = false
        });

    private readonly ConcurrentDictionary<string, TaskCompletionSource<string>> _approvals = new();

    public ChannelReader<SessionEvent> Events => _events.Reader;

    public ValueTask OnEventAsync(SessionEvent sessionEvent, CancellationToken cancellationToken) =>
        _events.Writer.WriteAsync(sessionEvent, cancellationToken);

    public async ValueTask<bool> RequestApprovalAsync(
        ApprovalRequestEvent request,
        CancellationToken cancellationToken)
    {
        var decision = await RequestApprovalDecisionAsync(request, cancellationToken).ConfigureAwait(false);
        return decision is "allow" or "allow_session";
    }

    public async ValueTask<string> RequestApprovalDecisionAsync(
        ApprovalRequestEvent request,
        CancellationToken cancellationToken)
    {
        var completion = new TaskCompletionSource<string>(TaskCreationOptions.RunContinuationsAsynchronously);
        _approvals[request.ApprovalId] = completion;

        try
        {
            await _events.Writer.WriteAsync(new SessionEvent(
                SessionEventKind.ApprovalRequested,
                Name: request.Name,
                Args: request.Args,
                ApprovalId: request.ApprovalId,
                Action: request.Action,
                Resource: request.Resource,
                Reason: request.Reason,
                CallId: request.CallId), cancellationToken).ConfigureAwait(false);
            return await completion.Task.WaitAsync(cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            // Turn cancelled or session closed while the panel was open.
            try
            {
                await _events.Writer.WriteAsync(new SessionEvent(
                    SessionEventKind.ApprovalResolved,
                    ApprovalId: request.ApprovalId,
                    Decision: "deny"), CancellationToken.None).ConfigureAwait(false);
            }
            catch (ChannelClosedException)
            {
            }
            return "deny";
        }
        catch (ChannelClosedException)
        {
            return "deny";
        }
        finally
        {
            _approvals.TryRemove(request.ApprovalId, out _);
        }
    }

    public bool ResolveApprovalDecision(string approvalId, string decision)
    {
        if (!_approvals.TryGetValue(approvalId, out var completion))
        {
            return false;
        }

        return completion.TrySetResult(decision);
    }

    public void Complete() => _events.Writer.TryComplete();
}
