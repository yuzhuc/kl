using System.Diagnostics;
using System.Text;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.Services;

/// <summary>
/// Registers the GUI as a login item: the Windows Run key, a Linux autostart
/// entry, or a macOS LaunchAgent. The entry starts the tray shell so the
/// background core comes up with it.
/// </summary>
public static class StartupRegistration
{
    private const string RunKey = @"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ValueName = "KL";
    private const string LaunchAgentName = "com.kl.gui.plist";

    /// <summary>Turns the login entry on or off; throws when the platform rejects the update.</summary>
    public static void SetEnabled(bool enabled, string? executablePath = null)
    {
        var executable = executablePath ?? Environment.ProcessPath
            ?? throw new InvalidOperationException(Loc.T("无法确定 KL 可执行文件路径。"));

        if (OperatingSystem.IsWindows())
        {
            SetWindows(enabled, executable);
        }
        else if (OperatingSystem.IsLinux())
        {
            SetLinux(enabled, executable);
        }
        else if (OperatingSystem.IsMacOS())
        {
            SetMac(enabled, executable);
        }
        else
        {
            throw new PlatformNotSupportedException(Loc.T("当前系统不支持开机启动。"));
        }
    }

    private static void SetWindows(bool enabled, string executable)
    {
        var (exitCode, output) = enabled
            ? Run("add", $"\"{RunKey}\" /v {ValueName} /t REG_SZ /d \"\\\"{executable}\\\" --tray\" /f")
            : Run("delete", $"\"{RunKey}\" /v {ValueName} /f");
        if (exitCode != 0)
        {
            throw new InvalidOperationException(output.Trim().Length == 0
                ? Loc.T("无法更新开机启动设置。")
                : output.Trim());
        }
    }

    private static void SetLinux(bool enabled, string executable)
    {
        var config = Environment.GetEnvironmentVariable("XDG_CONFIG_HOME");
        if (string.IsNullOrWhiteSpace(config))
        {
            var home = Environment.GetEnvironmentVariable("HOME")
                ?? throw new InvalidOperationException(Loc.T("无法确定用户主目录。"));
            config = Path.Combine(home, ".config");
        }
        var directory = Path.Combine(config, "autostart");
        var file = Path.Combine(directory, "kl.desktop");
        if (!enabled)
        {
            File.Delete(file);
            return;
        }
        Directory.CreateDirectory(directory);
        var entry = new StringBuilder()
            .AppendLine("[Desktop Entry]")
            .AppendLine("Type=Application")
            .AppendLine("Name=KL")
            .AppendLine($"Exec=\"{executable}\" --tray")
            .AppendLine("Terminal=false")
            .AppendLine("X-GNOME-Autostart-enabled=true")
            .ToString();
        File.WriteAllText(file, entry);
    }

    private static void SetMac(bool enabled, string executable)
    {
        var home = Environment.GetEnvironmentVariable("HOME")
            ?? throw new InvalidOperationException(Loc.T("无法确定用户主目录。"));
        var directory = Path.Combine(home, "Library", "LaunchAgents");
        var file = Path.Combine(directory, LaunchAgentName);
        if (!enabled)
        {
            File.Delete(file);
            return;
        }
        Directory.CreateDirectory(directory);
        var plist = $"""
            <?xml version="1.0" encoding="UTF-8"?>
            <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
            <plist version="1.0">
            <dict>
              <key>Label</key>
              <string>com.kl.gui</string>
              <key>ProgramArguments</key>
              <array>
                <string>{Escape(executable)}</string>
                <string>--tray</string>
              </array>
              <key>RunAtLoad</key>
              <true/>
            </dict>
            </plist>
            """;
        File.WriteAllText(file, plist);
    }

    private static string Escape(string value) =>
        value.Replace("&", "&amp;").Replace("<", "&lt;").Replace(">", "&gt;");

    private static (int ExitCode, string Output) Run(string verb, string arguments)
    {
        using var process = Process.Start(new ProcessStartInfo
        {
            FileName = "reg.exe",
            Arguments = $"{verb} {arguments}",
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
            CreateNoWindow = true
        }) ?? throw new InvalidOperationException(Loc.T("无法启动 reg.exe。"));
        var output = process.StandardOutput.ReadToEnd() + process.StandardError.ReadToEnd();
        process.WaitForExit();
        return (process.ExitCode, output);
    }
}
