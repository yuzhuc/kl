using static Kl.Gui.Tests.SplashCaptureNative;

namespace Kl.Gui.Tests;

/// <summary>Exercises the real Win32 splash: window, message pump, paint, close.</summary>
public sealed class NativeSplashTests
{
    [Fact]
    public void ShowsReportsAndClosesWithoutCrashing()
    {
        if (!OperatingSystem.IsWindows())
        {
            return;
        }

        NativeSplash.Report(0, "before show");
        NativeSplash.Show();
        try
        {
            NativeSplash.Report(0, "GUI 加载中");
            Thread.Sleep(200);
            NativeSplash.Report(1, "界面加载中");
            NativeSplash.Report(2, "connecting core");
            NativeSplash.Report(3, "就绪");
            Thread.Sleep(200);
            NativeSplash.Show();
        }
        finally
        {
            NativeSplash.Close();
        }
        NativeSplash.Close();
    }
}

public sealed class NativeSplashCaptureTests
{
    [Fact]
    public void CapturesSplashCardBitmap()
    {
        if (!OperatingSystem.IsWindows())
        {
            return;
        }
        const string path = "D:\\kl\\splash-check.bmp";
        NativeSplash.Show();
        try
        {
            NativeSplash.Report(0, "GUI test");
            System.Threading.Thread.Sleep(150);
            NativeSplash.Report(3, "done");
            System.Threading.Thread.Sleep(150);
            var hwnd = (IntPtr)typeof(NativeSplash).GetField("_hwnd", System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.NonPublic)!.GetValue(null)!;
            Assert.NotEqual(IntPtr.Zero, hwnd);
            CaptureWindow(hwnd, path);
        }
        finally
        {
            NativeSplash.Close();
        }
        Assert.True(System.IO.File.Exists(path));
        try { System.IO.File.Delete(path); } catch (Exception) { }
    }

    private static void CaptureWindow(IntPtr hwnd, string path)
    {
        GetWindowRect(hwnd, out var rect);
        int width = rect.Right - rect.Left;
        int height = rect.Bottom - rect.Top;
        IntPtr windowDc = GetWindowDC(hwnd);
        IntPtr memDc = CreateCompatibleDC(windowDc);
        IntPtr bitmap = CreateCompatibleBitmap(windowDc, width, height);
        IntPtr old = SelectObject(memDc, bitmap);
        try
        {
            PrintWindow(hwnd, memDc, 0);
            var info = new BitmapInfoHeader { Size = 40, Width = width, Height = height, Planes = 1, BitCount = 32, Compression = 0 };
            var pixels = new byte[width * height * 4];
            GetDIBits(memDc, bitmap, 0, (uint)height, pixels, ref info, 0);
            using var stream = System.IO.File.Create(path);
            using var writer = new System.IO.BinaryWriter(stream);
            writer.Write((ushort)0x4D42);
            writer.Write(54 + pixels.Length);
            writer.Write(0);
            writer.Write(54);
            writer.Write(40);
            writer.Write(width);
            writer.Write(height);
            writer.Write((ushort)1);
            writer.Write((ushort)32);
            writer.Write(0);
            writer.Write(pixels.Length);
            writer.Write(0);
            writer.Write(0);
            writer.Write(0);
            writer.Write(0);
            writer.Write(pixels);
        }
        finally
        {
            SelectObject(memDc, old);
            DeleteObject(bitmap);
            DeleteDC(memDc);
            ReleaseDC(hwnd, windowDc);
        }
    }
}
