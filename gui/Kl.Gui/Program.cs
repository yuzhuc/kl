using Avalonia;
using System;
using Kl.Gui.Services;

namespace Kl.Gui;

class Program
{
    // Initialization code. Don't use any Avalonia, third-party APIs or any
    // SynchronizationContext-reliant code before AppMain is called: things aren't initialized
    // yet and stuff might break.
    internal static readonly long StartTick = Environment.TickCount64;

    [STAThread]
    public static void Main(string[] args)
    {
        if (!SingleInstance.TryFirstInstance())
        {
            SingleInstance.SignalExisting();
            return;
        }

        AppDomain.CurrentDomain.UnhandledException += (_, eventArgs) =>
            LogCrash("unhandled", eventArgs.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, eventArgs) =>
        {
            LogCrash("task", eventArgs.Exception);
            eventArgs.SetObserved();
        };
        if (!IsQuietStart(args))
        {
            NativeSplash.Show();
            AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: splash shown in " + (Environment.TickCount64 - StartTick) + "ms");
        }
        try
        {
            BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
        }
        finally
        {
            NativeSplash.Close();
        }
    }

    internal static bool IsQuietStart(string[] args) =>
        Environment.GetEnvironmentVariable("KL_GUI_SMOKE_EXIT") == "1"
        || Environment.GetEnvironmentVariable("KL_GUI_CAPTURE") == "1"
        || args.Contains("--tray");

    private static void LogCrash(string source, Exception? error) =>
        AppLog.Write(KlDataPaths.Default.HomeDirectory, $"{source}: {error}");

    private static bool IsCapture =>
        Environment.GetEnvironmentVariable("KL_GUI_CAPTURE") == "1";

    // Avalonia configuration, don't remove; also used by visual designer.
    public static AppBuilder BuildAvaloniaApp()
    {
        var builder = AppBuilder.Configure<App>().UsePlatformDetect();
        if (IsCapture)
        {
            // CPU rendering keeps PrintWindow from returning a black GPU surface.
            builder = builder.With(new Win32PlatformOptions
            {
                RenderingMode = [Win32RenderingMode.Software],
                CompositionMode = [Win32CompositionMode.RedirectionSurface]
            });
        }

        return builder
            .WithInterFont()
            .LogToTrace();
    }
}
