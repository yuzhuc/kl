using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Platform;
using Avalonia.Threading;
using Kl.Gui.Services;
using Microsoft.Web.WebView2.Core;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.Controls;

/// <summary>Hosts a WebView2 browser in an Avalonia native child window.</summary>
public sealed class WebViewHost : NativeControlHost
{
    private const uint WsChild = 0x40000000;
    private const uint WsClipChildren = 0x02000000;
    private const uint WsClipSiblings = 0x04000000;
    private const int SwHide = 0;
    private const int SwShow = 5;

    private static Task<CoreWebView2Environment>? _environmentTask;
    private IntPtr _window;
    private CoreWebView2Controller? _controller;
    private CoreWebView2? _webView;
    private string? _pendingUrl;
    private bool _initializing;
    private bool _shown;
    private bool _disposed;

    public WebViewHost()
    {
        SizeChanged += (_, _) => UpdateBounds();
    }

    public event Action<string?>? TitleChanged;
    public event Action<string?>? AddressChanged;
    public event Action<bool>? LoadingChanged;
    public event Action<string>? Failed;

    public bool IsReady => _webView is not null;

    public void SetShown(bool shown)
    {
        // Keep the Avalonia host attached so prewarm can create the controller;
        // ShowWindow is what actually reveals or hides the native child.
        _shown = shown;
        ApplyShown();
    }

    public void Navigate(Uri uri)
    {
        if (_disposed)
        {
            return;
        }

        _shown = true;
        ApplyShown();
        _pendingUrl = uri.AbsoluteUri;
        if (_webView is not null)
        {
            _webView.Navigate(_pendingUrl);
            _pendingUrl = null;
            return;
        }

        _ = InitializeAsync();
    }

    public void Reload() => _webView?.Reload();

    public void GoBack()
    {
        if (_webView?.CanGoBack == true)
        {
            _webView.GoBack();
        }
    }

    public void GoForward()
    {
        if (_webView?.CanGoForward == true)
        {
            _webView.GoForward();
        }
    }

    protected override IPlatformHandle CreateNativeControlCore(IPlatformHandle parent)
    {
        _window = CreateWindowExW(0, "STATIC", null,
            WsChild | WsClipChildren | WsClipSiblings,
            0, 0, 1, 1, parent.Handle, IntPtr.Zero, GetModuleHandle(null), IntPtr.Zero);
        if (_window == IntPtr.Zero)
        {
            throw new InvalidOperationException("could not create the WebView host window");
        }

        ApplyShown();
        _ = InitializeAsync();
        return new PlatformHandle(_window, "HWND");
    }

    protected override void DestroyNativeControlCore(IPlatformHandle control)
    {
        Close();
        if (_window != IntPtr.Zero)
        {
            DestroyWindow(_window);
            _window = IntPtr.Zero;
        }
    }

    public void Close()
    {
        _disposed = true;
        _pendingUrl = null;
        if (_webView is not null)
        {
            _webView.DocumentTitleChanged -= OnDocumentTitleChanged;
            _webView.SourceChanged -= OnSourceChanged;
            _webView.NavigationStarting -= OnNavigationStarting;
            _webView.NavigationCompleted -= OnNavigationCompleted;
            _webView.NewWindowRequested -= OnNewWindowRequested;
            _webView = null;
        }

        if (_controller is not null)
        {
            _controller.IsVisible = false;
            _controller.Close();
            _controller = null;
        }
    }

    private async Task InitializeAsync()
    {
        if (_initializing || _window == IntPtr.Zero || _disposed)
        {
            return;
        }

        _initializing = true;
        try
        {
            var environment = await GetEnvironmentAsync();
            if (_disposed || _window == IntPtr.Zero)
            {
                return;
            }

            _controller = await environment.CreateCoreWebView2ControllerAsync(_window);
            if (_disposed)
            {
                _controller.Close();
                _controller = null;
                return;
            }

            _webView = _controller.CoreWebView2;
            _webView.DocumentTitleChanged += OnDocumentTitleChanged;
            _webView.SourceChanged += OnSourceChanged;
            _webView.NavigationStarting += OnNavigationStarting;
            _webView.NavigationCompleted += OnNavigationCompleted;
            _webView.NewWindowRequested += OnNewWindowRequested;
            _controller.BoundsMode = CoreWebView2BoundsMode.UseRawPixels;
            _controller.ShouldDetectMonitorScaleChanges = false;
            UpdateBounds();
            ApplyShown();
            if (_pendingUrl is { } url)
            {
                _pendingUrl = null;
                _webView.Navigate(url);
            }
        }
        catch (WebView2RuntimeNotFoundException error)
        {
            _initializing = false;
            AppLog.Write(KlDataPaths.Default.HomeDirectory, $"WebView2 runtime missing: {error}");
            Dispatcher.UIThread.Post(() =>
                Failed?.Invoke(Loc.T("无法启动内置浏览器：未找到 Microsoft Edge WebView2 运行时。")));
            return;
        }
        catch (Exception error)
        {
            _initializing = false;
            AppLog.Write(KlDataPaths.Default.HomeDirectory, $"WebView2 init failed: {error}");
            Dispatcher.UIThread.Post(() =>
                Failed?.Invoke(Loc.F("内置浏览器初始化失败：{0}", error.Message)));
            return;
        }

        _initializing = false;
    }

    private static Task<CoreWebView2Environment> GetEnvironmentAsync()
    {
        if (_environmentTask is { IsFaulted: false } task)
        {
            return task;
        }

        var options = new CoreWebView2EnvironmentOptions();
        if (Environment.GetEnvironmentVariable("KL_GUI_CAPTURE") == "1")
        {
            options.AdditionalBrowserArguments = "--disable-gpu";
        }

        var userDataFolder = Path.Combine(KlDataPaths.Default.GuiDirectory, "webview2");
        Directory.CreateDirectory(KlDataPaths.Default.GuiDirectory);
        _environmentTask = CoreWebView2Environment.CreateAsync(null, userDataFolder, options);
        return _environmentTask;
    }

    private void UpdateBounds()
    {
        if (_controller is null)
        {
            return;
        }

        var scale = TopLevel.GetTopLevel(this)?.RenderScaling ?? 1;
        var width = Math.Max(1, (int)Math.Round(Bounds.Width * scale));
        var height = Math.Max(1, (int)Math.Round(Bounds.Height * scale));
        _controller.RasterizationScale = scale;
        _controller.Bounds = new System.Drawing.Rectangle(0, 0, width, height);
    }

    private void ApplyShown()
    {
        var visible = _shown && !_disposed;
        if (_controller is not null)
        {
            _controller.IsVisible = visible;
        }

        if (_window != IntPtr.Zero)
        {
            ShowWindow(_window, visible ? SwShow : SwHide);
        }
    }

    private void OnDocumentTitleChanged(object? sender, object eventArgs) =>
        TitleChanged?.Invoke(_webView?.DocumentTitle);

    private void OnSourceChanged(object? sender, CoreWebView2SourceChangedEventArgs eventArgs) =>
        AddressChanged?.Invoke(_webView?.Source);

    private void OnNavigationStarting(object? sender, CoreWebView2NavigationStartingEventArgs eventArgs) =>
        LoadingChanged?.Invoke(true);

    private void OnNavigationCompleted(object? sender, CoreWebView2NavigationCompletedEventArgs eventArgs)
    {
        LoadingChanged?.Invoke(false);
        if (!eventArgs.IsSuccess)
        {
            Failed?.Invoke(Loc.T("无法加载页面。"));
            return;
        }

        if (Environment.GetEnvironmentVariable("KL_GUI_CAPTURE_WEBVIEW") == "1")
        {
            _ = CapturePreviewAsync();
        }
    }

    private async Task CapturePreviewAsync()
    {
        try
        {
            var folder = KlDataPaths.Default.GuiDirectory;
            Directory.CreateDirectory(folder);
            await using var stream = File.Create(Path.Combine(folder, "browser-capture.png"));
            await _webView!.CapturePreviewAsync(
                CoreWebView2CapturePreviewImageFormat.Png,
                stream);
        }
        catch (Exception error)
        {
            AppLog.Write(KlDataPaths.Default.HomeDirectory, $"WebView2 preview failed: {error.Message}");
        }
    }

    private void OnNewWindowRequested(object? sender, CoreWebView2NewWindowRequestedEventArgs eventArgs)
    {
        // Keep target=_blank links in the same panel tab.
        eventArgs.Handled = true;
        _webView?.Navigate(eventArgs.Uri);
    }

    [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateWindowExW(int exStyle, string className, string? windowName,
        uint style, int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance,
        IntPtr parameters);

    [DllImport("user32.dll")]
    private static extern bool DestroyWindow(IntPtr window);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr window, int command);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandle(string? moduleName);
}
