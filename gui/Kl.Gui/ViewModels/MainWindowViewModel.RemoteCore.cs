using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Avalonia;
using Avalonia.Controls;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    private string _remoteCoreEndpointDraft = string.Empty;
    private string _remoteCoreTokenDraft = string.Empty;
    private string _remoteCoreTlsFingerprintDraft = string.Empty;
    private string _remoteCoreStatus = string.Empty;

    private string RemoteTokenPath => Path.Combine(_homeDirectory, "credentials", "core.token");

    public string RemoteCoreEndpointDraft
    {
        get => _remoteCoreEndpointDraft;
        set
        {
            if (SetProperty(ref _remoteCoreEndpointDraft, value))
            {
                SetRemoteCoreStatus(string.Empty);
            }
        }
    }

    public string RemoteCoreTokenDraft
    {
        get => _remoteCoreTokenDraft;
        set
        {
            if (SetProperty(ref _remoteCoreTokenDraft, value))
            {
                SetRemoteCoreStatus(string.Empty);
            }
        }
    }

    public string RemoteCoreTlsFingerprintDraft
    {
        get => _remoteCoreTlsFingerprintDraft;
        set
        {
            if (SetProperty(ref _remoteCoreTlsFingerprintDraft, value))
            {
                SetRemoteCoreStatus(string.Empty);
            }
        }
    }

    public string RemoteCoreStatus => _remoteCoreStatus;
    public bool HasRemoteCoreStatus => _remoteCoreStatus.Length > 0;

    private bool _isRemoteCoreTesting;
    public bool IsRemoteCoreTesting
    {
        get => _isRemoteCoreTesting;
        private set
        {
            if (SetProperty(ref _isRemoteCoreTesting, value))
            {
                OnPropertyChanged(nameof(CanTestRemoteCore));
            }
        }
    }

    public bool CanTestRemoteCore => !IsRemoteCoreTesting;

    /// <summary>Tests the draft endpoint/token without saving them.</summary>
    public async Task TestRemoteCoreConnectionAsync()
    {
        if (IsRemoteCoreTesting)
        {
            return;
        }

        var endpoint = _remoteCoreEndpointDraft.Trim();
        var token = _remoteCoreTokenDraft.Trim();
        var fingerprint = LocalSocketConnection.NormalizeFingerprint(_remoteCoreTlsFingerprintDraft);
        if (endpoint.Length > 0 && !LocalSocketConnection.TryParseTcp(endpoint, out _, out _))
        {
            SetRemoteCoreStatus(Loc.T("地址格式应为 tcp:// 或 tls://主机:端口。"));
            return;
        }
        if (endpoint.Length > 0 && token.Length == 0 && !IsLoopbackEndpoint(endpoint))
        {
            SetRemoteCoreStatus(Loc.T("连接非本机地址需要访问令牌。"));
            return;
        }
        if (!ValidateTlsFingerprint(endpoint, fingerprint))
        {
            return;
        }

        IsRemoteCoreTesting = true;
        SetRemoteCoreStatus(Loc.T("正在测试 KL Core 连接…"));
        try
        {
            if (endpoint.Length == 0)
            {
                var snapshot = await _core.LoadSnapshotAsync(CancellationToken.None).ConfigureAwait(true);
                SetRemoteCoreStatus(snapshot.Success
                    ? Loc.F("当前 Core 可用：{0}（协议 v{1}）", (snapshot.CoreVersion), (snapshot.ProtocolVersion))
                    : Loc.F("当前 Core 连接失败：{0}", (snapshot.Error)));
                return;
            }

            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            await using var client = await KlCoreClient.ConnectAsync(
                new KlClientOptions
                {
                    Endpoint = endpoint,
                    Token = token,
                    TlsFingerprint = fingerprint.Length == 0 ? null : fingerprint
                },
                timeout.Token).ConfigureAwait(true);
            await client.PingAsync("remote-core-test", timeout.Token).ConfigureAwait(true);
            SetRemoteCoreStatus(Loc.F("连接成功：{0}。保存并重启 KL 后使用此 Core。", (endpoint)));
        }
        catch (OperationCanceledException)
        {
            SetRemoteCoreStatus(Loc.T("连接超时：10 秒内没有收到响应。"));
        }
        catch (Exception error)
        {
            SetRemoteCoreStatus(Loc.F("连接失败：{0}", (error.Message)));
        }
        finally
        {
            IsRemoteCoreTesting = false;
        }
    }

    private void LoadRemoteCoreSettings()
    {
        _remoteCoreEndpointDraft = _state.RemoteCoreEndpoint ?? string.Empty;
        _remoteCoreTlsFingerprintDraft = _state.RemoteCoreTlsFingerprint ?? string.Empty;
        try
        {
            _remoteCoreTokenDraft = File.Exists(RemoteTokenPath)
                ? File.ReadAllText(RemoteTokenPath).Trim()
                : string.Empty;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _remoteCoreTokenDraft = string.Empty;
        }
    }

    /// <summary>Saves the remote endpoint; CoreSessionService picks it up on restart.</summary>
    public void SaveRemoteCoreSettings()
    {
        var endpoint = _remoteCoreEndpointDraft.Trim();
        if (endpoint.Length > 0 && !LocalSocketConnection.TryParseTcp(endpoint, out _, out _))
        {
            SetRemoteCoreStatus(Loc.T("地址格式应为 tcp:// 或 tls://主机:端口。"));
            return;
        }

        var fingerprint = LocalSocketConnection.NormalizeFingerprint(_remoteCoreTlsFingerprintDraft);
        if (!ValidateTlsFingerprint(endpoint, fingerprint))
        {
            return;
        }

        var token = _remoteCoreTokenDraft.Trim();
        if (endpoint.Length > 0 && token.Length == 0 && !IsLoopbackEndpoint(endpoint))
        {
            SetRemoteCoreStatus(Loc.T("连接非本机地址需要访问令牌。"));
            return;
        }

        try
        {
            var directory = Path.GetDirectoryName(RemoteTokenPath);
            if (!string.IsNullOrEmpty(directory))
            {
                Directory.CreateDirectory(directory);
            }
            if (token.Length == 0)
            {
                if (File.Exists(RemoteTokenPath))
                {
                    File.Delete(RemoteTokenPath);
                }
            }
            else
            {
                if (!OperatingSystem.IsWindows() && File.Exists(RemoteTokenPath))
                {
                    File.SetUnixFileMode(RemoteTokenPath, UnixFileMode.UserRead | UnixFileMode.UserWrite);
                }
                var options = new FileStreamOptions
                {
                    Mode = FileMode.Create,
                    Access = FileAccess.Write,
                    Share = FileShare.None
                };
                if (!OperatingSystem.IsWindows())
                {
                    options.UnixCreateMode = UnixFileMode.UserRead | UnixFileMode.UserWrite;
                }
                using (var stream = new FileStream(RemoteTokenPath, options))
                using (var writer = new StreamWriter(stream))
                {
                    writer.Write(token);
                }
                if (!OperatingSystem.IsWindows())
                {
                    File.SetUnixFileMode(RemoteTokenPath, UnixFileMode.UserRead | UnixFileMode.UserWrite);
                }
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            SetRemoteCoreStatus(Loc.F("保存令牌失败：{0}", (error.Message)));
            return;
        }

        _state.RemoteCoreEndpoint = endpoint.Length == 0 ? null : endpoint;
        _state.RemoteCoreTlsFingerprint = fingerprint.Length == 0 ? null : fingerprint;
        SaveState();
        OnPropertyChanged(nameof(RemoteCoreConnectionLabel));
        RefreshCredentials();
        SetRemoteCoreStatus(Loc.T("已保存。重启 KL 后生效。"));
    }

    public void ClearRemoteCoreSettings()
    {
        _remoteCoreEndpointDraft = string.Empty;
        _remoteCoreTokenDraft = string.Empty;
        _remoteCoreTlsFingerprintDraft = string.Empty;
        OnPropertyChanged(nameof(RemoteCoreEndpointDraft));
        OnPropertyChanged(nameof(RemoteCoreTokenDraft));
        OnPropertyChanged(nameof(RemoteCoreTlsFingerprintDraft));
        _state.RemoteCoreEndpoint = null;
        _state.RemoteCoreTlsFingerprint = null;
        try
        {
            if (File.Exists(RemoteTokenPath))
            {
                File.Delete(RemoteTokenPath);
            }
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
        }
        SaveState();
        OnPropertyChanged(nameof(RemoteCoreConnectionLabel));
        RefreshCredentials();
        SetRemoteCoreStatus(Loc.T("已清除。重启 KL 后使用本地 Core。"));
    }

    /// <summary>tls:// needs a 64-character SHA-256 fingerprint; plain tcp:// must not carry one.</summary>
    private bool ValidateTlsFingerprint(string endpoint, string fingerprint)
    {
        if (fingerprint.Length > 0
            && (fingerprint.Length != 64 || !fingerprint.All(Uri.IsHexDigit)))
        {
            SetRemoteCoreStatus(Loc.T("TLS 指纹应为 64 位十六进制 SHA-256。"));
            return false;
        }
        if (endpoint.StartsWith("tls://", StringComparison.OrdinalIgnoreCase)
            && fingerprint.Length == 0)
        {
            SetRemoteCoreStatus(Loc.T("tls:// 地址需要服务器启动时打印的证书指纹。"));
            return false;
        }
        return true;
    }

    private static bool IsLoopbackEndpoint(string endpoint)
    {
        if (!LocalSocketConnection.TryParseTcp(endpoint, out var host, out _))
        {
            return false;
        }
        return host.Equals("localhost", StringComparison.OrdinalIgnoreCase)
            || (System.Net.IPAddress.TryParse(host, out var address)
                && System.Net.IPAddress.IsLoopback(address));
    }

    private void SetRemoteCoreStatus(string status)
    {
        if (_remoteCoreStatus == status)
        {
            return;
        }
        _remoteCoreStatus = status;
        OnPropertyChanged(nameof(RemoteCoreStatus));
        OnPropertyChanged(nameof(HasRemoteCoreStatus));
    }

    /// <summary>Writes the draft to the home AGENTS.md; Core reads it on the next turn.</summary>
    public void SaveAgents()
    {
        if (_agentsDraft.Length > MaxAgentsFileCharacters)
        {
            SetAgentsStatus(Loc.F("AGENTS.md 不能超过 {0} KiB。", (MaxAgentsFileCharacters / 1024)));
            return;
        }

        try
        {
            var directory = Path.GetDirectoryName(_agentsPath);
            if (!string.IsNullOrEmpty(directory))
            {
                Directory.CreateDirectory(directory);
            }
            File.WriteAllText(_agentsPath, _agentsDraft);
            SetAgentsStatus(Loc.T("已保存。下一个回合生效。"));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            SetAgentsStatus(Loc.F("保存失败：{0}", (error.Message)));
        }
    }

    private void SetAgentsStatus(string status)
    {
        if (_agentsStatus == status)
        {
            return;
        }
        _agentsStatus = status;
        OnPropertyChanged(nameof(AgentsStatus));
        OnPropertyChanged(nameof(HasAgentsStatus));
    }
}
