using System;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

using Kl.Gui.ViewModels;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui;

public partial class App : Application
{
    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
#if DEBUG
        this.AttachDeveloperTools();
#endif
        Resources["ContentFont"] = new FontFamily("Inter, Segoe UI Variable Text, Segoe UI, Microsoft YaHei UI");
        Resources["CodeFont"] = new FontFamily("Cascadia Mono, Consolas");
        Resources["UiFontWeight"] = FontWeight.Normal;
        Resources["ContentFontWeight"] = FontWeight.Normal;
        Resources["CodeFontWeight"] = FontWeight.Normal;
    }

    private TrayIcon? _tray;

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            var smoke = Environment.GetEnvironmentVariable("KL_GUI_SMOKE_EXIT") == "1";
            desktop.ShutdownMode = smoke
                ? ShutdownMode.OnLastWindowClose
                : ShutdownMode.OnExplicitShutdown;
            var args = Environment.GetCommandLineArgs();
            var quiet = Program.IsQuietStart(args);
            if (quiet)
            {
                var window = new MainWindow();
                AttachMainWindow(desktop, window);
                if (args.Contains("--tray"))
                {
                    window.Opened += (_, _) => window.Hide();
                }
            }
            else
            {
                // The native KL card is already up on its own thread; build the window now.
                Dispatcher.UIThread.Post(() => _ = StartupAsync(desktop), DispatcherPriority.Background);
            }
        }

        base.OnFrameworkInitializationCompleted();
    }

    // Staged cold start. The splash card is already visible when this runs.
    private async Task StartupAsync(IClassicDesktopStyleApplicationLifetime desktop)
    {
        try
        {
            NativeSplash.Report(0, "GUI 加载中");
            var stateStore = new StateStore();
            var bootState = stateStore.Load();
            Services.Localization.Apply(bootState.Language);
            NativeSplash.Report(1, "界面加载中");
            var viewModel = await Task.Run(() => MainWindow.CreateViewModel(stateStore, bootState)); AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: viewmodel built in " + (Environment.TickCount64 - Program.StartTick) + "ms");
            var window = new MainWindow(viewModel);
            AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: window built in " + (Environment.TickCount64 - Program.StartTick) + "ms");
            AttachMainWindow(desktop, window);

            // Hand core progress to the main window: it already shows CoreStatusText and the banner.
            // The splash must not wait for a slow Core.
            NativeSplash.Report(2, viewModel.CoreStatusText);
            window.Show();
            NativeSplash.Report(3, "就绪");
            AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: main ready in " + (Environment.TickCount64 - Program.StartTick) + "ms");
            NativeSplash.Close();
            window.PrefetchOverlays();
        }
        catch (Exception error)
        {
            AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: " + error);
            NativeSplash.Close();
            throw;
        }
    }

    // Shared cold-start wiring: first-frame log, tray icon, single-instance server.
    private void AttachMainWindow(IClassicDesktopStyleApplicationLifetime desktop, MainWindow window)
    {
        EventHandler? onFirstFrame = null;
        onFirstFrame = (_, _) => { window.LayoutUpdated -= onFirstFrame; AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: first frame in " + (Environment.TickCount64 - Program.StartTick) + "ms"); };
        window.LayoutUpdated += onFirstFrame;
        desktop.MainWindow = window;
        MainWindow.CloseToTrayEnabled = true;
        _tray = CreateTray(window, desktop);
        TrayIcon.SetIcons(this, new TrayIcons { _tray });
        SingleInstance.StartServer(() => Dispatcher.UIThread.Post(() => ShowWindow(window)));
    }

    private TrayIcon CreateTray(
        MainWindow window,
        IClassicDesktopStyleApplicationLifetime desktop)
    {
        var tray = new TrayIcon
        {
            Icon = new WindowIcon(AssetLoader.Open(new Uri("avares://kl/Assets/kl.ico"))),
            ToolTipText = "KL",
            IsVisible = true
        };
        var menu = new NativeMenu();
        var open = new NativeMenuItem(Loc.T("打开 KL"));
        open.Click += (_, _) => ShowWindow(window);
        var exit = new NativeMenuItem(Loc.T("退出 KL 后台"));
        exit.Click += async (_, _) => await window.ExitBackgroundAsync();
        menu.Items.Add(open);
        menu.Items.Add(new NativeMenuItemSeparator());
        menu.Items.Add(exit);
        tray.Menu = menu;
        tray.Clicked += (_, _) => ToggleWindow(window);
        return tray;
    }

    private static void ToggleWindow(MainWindow window)
    {
        if (!window.IsVisible || window.WindowState == WindowState.Minimized)
        {
            ShowWindow(window);
            return;
        }
        if (IsCovered(window))
        {
            // A click on the tray moves focus away from the window, so IsActive
            // cannot tell whether it was visible and on top; probe the z-order.
            window.Activate();
            return;
        }
        window.Hide();
    }

    private static bool IsCovered(MainWindow window)
    {
        if (!OperatingSystem.IsWindows())
        {
            return !window.IsActive;
        }
        if (window.TryGetPlatformHandle()?.Handle is not { } handle || handle == IntPtr.Zero)
        {
            return !window.IsActive;
        }
        var center = window.PointToScreen(new Point(window.Bounds.Width / 2, window.Bounds.Height / 2));
        var top = WindowFromPoint(new NativePoint
        {
            X = center.X,
            Y = center.Y
        });
        return top != IntPtr.Zero && GetAncestor(top, GA_ROOT) != handle;
    }

    private const uint GA_ROOT = 2;

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(NativePoint point);

    [DllImport("user32.dll")]
    private static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);

    private static void ShowWindow(MainWindow window)
    {
        window.Show();
        if (window.WindowState == WindowState.Minimized)
        {
            window.WindowState = WindowState.Normal;
        }
        window.Activate();
    }
}