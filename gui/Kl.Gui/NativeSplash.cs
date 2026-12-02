using System;
using System.Runtime.InteropServices;
using System.Threading;

namespace Kl.Gui;

/// <summary>
/// Cold-start KL card on its own STA thread with a private message pump, so the card
/// stays responsive (and the cursor stays normal) while the main thread parses the
/// heavy MainWindow XAML. Pure Win32 plus GDI: no framework to load first.
/// </summary>
internal static class NativeSplash
{
    private const int BaseWidth = 520;
    private const int BaseHeight = 400;
    private const int StepCount = 4;
    private const string ClassName = "KL_SPLASH_CARD";

    private const uint WsPopup = 0x80000000;
    private const uint WsExTopmost = 0x00000008;
    private const uint WsExToolWindow = 0x00000080;
    private const uint WsExNoActivate = 0x08000000;
    private const uint WmPaint = 0x000F;
    private const uint WmClose = 0x0010;
    private const uint WmDestroy = 0x0002;
    private const uint WmEraseBackground = 0x0014;
    private const int SwShow = 5;

    private static readonly object Gate = new();
    private static Thread? _thread;
    private static IntPtr _hwnd;
    private static int _stage;
    private static readonly string[] Texts = new string[StepCount];
    private static readonly bool[] Shown = new bool[StepCount];
    private static WndProcDelegate? _wndProcKeepAlive;
    private static ManualResetEventSlim? _ready;
    public static void Show()
    {
        lock (Gate)
        {
            if (_thread is not null && _thread.IsAlive)
            {
                return;
            }
            _stage = 0;
            Array.Clear(Texts, 0, Texts.Length);
            Array.Clear(Shown, 0, Shown.Length);
            Shown[0] = true;
            Texts[0] = "KL";
            _ready = new ManualResetEventSlim(false);
            _thread = new Thread(ThreadMain);
            _thread.IsBackground = true;
            if (OperatingSystem.IsWindows()) { _thread.SetApartmentState(ApartmentState.STA); }
            _thread.Start();
        }
        _ready?.Wait(TimeSpan.FromSeconds(5));
    }

    public static void Report(int stage, string detail)
    {
        IntPtr hwnd;
        lock (Gate)
        {
            var current = Math.Clamp(stage, 0, StepCount - 1);
            _stage = current;
            for (var i = 0; i <= current; i++)
            {
                Shown[i] = true;
            }
            Texts[current] = detail ?? string.Empty;
            hwnd = _hwnd;
        }
        if (hwnd != IntPtr.Zero)
        {
            InvalidateRect(hwnd, IntPtr.Zero, false);
        }
    }

    public static void Close()
    {
        Thread? thread;
        IntPtr hwnd;
        lock (Gate)
        {
            thread = _thread;
            hwnd = _hwnd;
            _thread = null;
        }
        if (hwnd != IntPtr.Zero)
        {
            PostMessageW(hwnd, WmClose, IntPtr.Zero, IntPtr.Zero);
        }
        try
        {
            thread?.Join(TimeSpan.FromSeconds(3));
        }
        catch (Exception)
        {
        }
    }
    private static void ThreadMain()
    {
        try
        {
            EnsureWindowClass();
            int width = BaseWidth;
            int height = BaseHeight;
            int x = (GetSystemMetrics(0) - width) / 2;
            int y = (GetSystemMetrics(1) - height) / 2;
            if (x < 0) { x = 0; }
            if (y < 0) { y = 0; }
            var hwnd = CreateWindowExW(WsExNoActivate | WsExToolWindow | WsExTopmost, ClassName, "kl", WsPopup, x, y, width, height, IntPtr.Zero, IntPtr.Zero, GetModuleHandleW(null), IntPtr.Zero);
            lock (Gate)
            {
                _hwnd = hwnd;
            }
            if (hwnd == IntPtr.Zero)
            {
                return;
            }
            ShowWindow(hwnd, SwShow);
            UpdateWindow(hwnd);
            _ready?.Set();
            MSG msg;
            int result;
            while ((result = GetMessageW(out msg, IntPtr.Zero, 0, 0)) != 0)
            {
                if (result == -1)
                {
                    break;
                }
                TranslateMessage(ref msg);
                DispatchMessageW(ref msg);
            }
        }
        finally
        {
            lock (Gate)
            {
                _hwnd = IntPtr.Zero;
            }
            _ready?.Set();
        }
    }

    private static IntPtr StaticWndProc(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam)
    {
        if (message == WmPaint)
        {
            PaintCard(hwnd);
            return IntPtr.Zero;
        }
        if (message == WmEraseBackground)
        {
            return (IntPtr)1;
        }
        if (message == WmClose)
        {
            DestroyWindow(hwnd);
            return IntPtr.Zero;
        }
        if (message == WmDestroy)
        {
            PostQuitMessage(0);
            return IntPtr.Zero;
        }
        return DefWindowProcW(hwnd, message, wParam, lParam);
    }
    private static void PaintCard(IntPtr hwnd)
    {
        if (GetClientRect(hwnd, out RECT area) == false)
        {
            return;
        }
        IntPtr hdc = IntPtr.Zero;
        PAINTSTRUCT paint = new() { Reserved = new byte[32] };
        try
        {
            hdc = BeginPaint(hwnd, ref paint);
            if (hdc == IntPtr.Zero)
            {
                return;
            }
            int width = area.Right - area.Left;
            int height = area.Bottom - area.Top;
            uint bg = 0x00141010;
            uint card = 0x001D1717;
            uint line = 0x00332A2A;
            uint rowBg = 0x00261E1E;
            uint white = 0x00FFFFFF;
            uint green = 0x0097CF6F;
            uint blue = 0x00EF8D5B;
            IntPtr bgBrush = CreateSolidBrush(bg);
            try
            {
                RECT full = area;
                FillRect(hdc, ref full, bgBrush);
            }
            finally
            {
                DeleteObject(bgBrush);
            }
            IntPtr cardRegion = CreateRoundRectRgn(16, 16, width - 16, height - 16, 18, 18);
            if (cardRegion != IntPtr.Zero)
            {
                IntPtr cardBrush = CreateSolidBrush(card);
                IntPtr lineBrush = CreateSolidBrush(line);
                try
                {
                    FillRgn(hdc, cardRegion, cardBrush);
                    FrameRgn(hdc, cardRegion, lineBrush, 1, 1);
                }
                finally
                {
                    DeleteObject(cardBrush);
                    DeleteObject(lineBrush);
                    DeleteObject(cardRegion);
                }
            }
            SetBkMode(hdc, 1);
            IntPtr titleFont = CreateFontW(-40, 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 0, 0, "Microsoft YaHei UI");
            if (titleFont != IntPtr.Zero)
            {
                IntPtr old = SelectObject(hdc, titleFont);
                SetTextColor(hdc, white);
                RECT title = new RECT { Left = 0, Top = 26, Right = width, Bottom = 92 };
                DrawTextW(hdc, "KL", 2, ref title, 1 | 4 | 32);
                SelectObject(hdc, old);
                DeleteObject(titleFont);
            }
            RECT divider = new RECT { Left = 40, Top = 110, Right = width - 40, Bottom = 111 };
            IntPtr divBrush = CreateSolidBrush(line);
            try
            {
                FillRect(hdc, ref divider, divBrush);
            }
            finally
            {
                DeleteObject(divBrush);
            }
            int stage;
            string[] texts = new string[StepCount];
            bool[] shown = new bool[StepCount];
            lock (Gate)
            {
                stage = _stage;
                Array.Copy(Texts, texts, StepCount);
                Array.Copy(Shown, shown, StepCount);
            }
            bool allDone = stage >= StepCount - 1;
            IntPtr textFont = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, "Microsoft YaHei UI");
            IntPtr glyphFont = CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, "Segoe UI Symbol");
            try
            {
                int rowTop = 138;
                for (var i = 0; i < StepCount; i++)
                {
                    if (!shown[i])
                    {
                        continue;
                    }
                    int rowBottom = rowTop + 42;
                    IntPtr rowRegion = CreateRoundRectRgn(48, rowTop, width - 48, rowBottom, 10, 10);
                    if (rowRegion != IntPtr.Zero)
                    {
                        IntPtr rowBrush = CreateSolidBrush(rowBg);
                        IntPtr rowLine = CreateSolidBrush(line);
                        try
                        {
                            FillRgn(hdc, rowRegion, rowBrush);
                            FrameRgn(hdc, rowRegion, rowLine, 1, 1);
                        }
                        finally
                        {
                            DeleteObject(rowBrush);
                            DeleteObject(rowLine);
                            DeleteObject(rowRegion);
                        }
                    }
                    bool done = i < stage || allDone;
                    if (glyphFont != IntPtr.Zero)
                    {
                        IntPtr old = SelectObject(hdc, glyphFont);
                        SetTextColor(hdc, done ? green : blue);
                        RECT glyph = new RECT { Left = 62, Top = rowTop, Right = 84, Bottom = rowBottom };
                        string mark = done ? "\u2713" : "\u25CF";
                        DrawTextW(hdc, mark, 1, ref glyph, 4 | 32);
                        SelectObject(hdc, old);
                    }
                    if (textFont != IntPtr.Zero)
                    {
                        IntPtr old = SelectObject(hdc, textFont);
                        SetTextColor(hdc, white);
                        RECT label = new RECT { Left = 88, Top = rowTop, Right = width - 60, Bottom = rowBottom };
                        string message = texts[i] ?? string.Empty;
                        DrawTextW(hdc, message, message.Length, ref label, 4 | 32);
                        SelectObject(hdc, old);
                    }
                    rowTop = rowBottom + 8;
                }
            }
            finally
            {
                if (textFont != IntPtr.Zero)
                {
                    DeleteObject(textFont);
                }
                if (glyphFont != IntPtr.Zero)
                {
                    DeleteObject(glyphFont);
                }
            }
        }
        finally
        {
            if (hdc != IntPtr.Zero)
            {
                EndPaint(hwnd, ref paint);
            }
        }
    }

    private static void EnsureWindowClass()
    {
        lock (Gate)
        {
            if (_wndProcKeepAlive is not null)
            {
                return;
            }
            _wndProcKeepAlive = StaticWndProc;
            var cls = new WNDCLASSEXW();
            cls.Size = (uint)Marshal.SizeOf<WNDCLASSEXW>();
            cls.Style = 3;
            cls.WndProc = _wndProcKeepAlive;
            cls.Instance = GetModuleHandleW(null);
            cls.Cursor = LoadCursorW(IntPtr.Zero, (IntPtr)32512);
            cls.Background = IntPtr.Zero;
            cls.ClassName = ClassName;
            RegisterClassExW(ref cls);
        }
    }
    private delegate IntPtr WndProcDelegate(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    private struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct POINT
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MSG
    {
        public IntPtr Hwnd;
        public uint Message;
        public IntPtr WParam;
        public IntPtr LParam;
        public uint Time;
        public POINT Point;
        public uint Private;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct PAINTSTRUCT
    {
        public IntPtr DeviceContext;
        [MarshalAs(UnmanagedType.Bool)]
        public bool Erase;
        public RECT Paint;
        [MarshalAs(UnmanagedType.Bool)]
        public bool Restore;
        [MarshalAs(UnmanagedType.Bool)]
        public bool Update;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 32)]
        public byte[] Reserved;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WNDCLASSEXW
    {
        public uint Size;
        public uint Style;
        public WndProcDelegate WndProc;
        public int ClassExtra;
        public int WindowExtra;
        public IntPtr Instance;
        public IntPtr Icon;
        public IntPtr Cursor;
        public IntPtr Background;
        public string? MenuName;
        public string ClassName;
        public IntPtr IconSmall;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern ushort RegisterClassExW(ref WNDCLASSEXW cls);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateWindowExW(uint exStyle, string className, string title, uint style, int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr param);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hwnd, int cmdShow);

    [DllImport("user32.dll")]
    private static extern bool UpdateWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern bool DestroyWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    private static extern int GetMessageW(out MSG message, IntPtr hwnd, uint min, uint max);

    [DllImport("user32.dll")]
    private static extern bool TranslateMessage(ref MSG message);

    [DllImport("user32.dll")]
    private static extern IntPtr DispatchMessageW(ref MSG message);

    [DllImport("user32.dll")]
    private static extern void PostQuitMessage(int code);

    [DllImport("user32.dll")]
    private static extern IntPtr DefWindowProcW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern IntPtr BeginPaint(IntPtr hwnd, ref PAINTSTRUCT paint);

    [DllImport("user32.dll")]
    private static extern bool EndPaint(IntPtr hwnd, ref PAINTSTRUCT paint);

    [DllImport("user32.dll")]
    private static extern bool GetClientRect(IntPtr hwnd, out RECT rect);

    [DllImport("user32.dll")]
    private static extern bool InvalidateRect(IntPtr hwnd, IntPtr rect, bool erase);

    [DllImport("user32.dll")]
    private static extern int GetSystemMetrics(int index);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr LoadCursorW(IntPtr instance, IntPtr resource);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandleW(string? module);

    [DllImport("gdi32.dll")]
    private static extern IntPtr CreateSolidBrush(uint color);

    [DllImport("gdi32.dll")]
    private static extern bool DeleteObject(IntPtr obj);

    [DllImport("gdi32.dll")]
    private static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);

    [DllImport("gdi32.dll")]
    private static extern int SetBkMode(IntPtr dc, int mode);

    [DllImport("gdi32.dll")]
    private static extern uint SetTextColor(IntPtr dc, uint color);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int DrawTextW(IntPtr dc, string text, int length, ref RECT rect, uint format);

    [DllImport("gdi32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateFontW(int height, int width, int escapement, int orientation, int weight, uint italic, uint underline, uint strikeout, uint charset, uint outPrecision, uint clipPrecision, uint quality, uint pitchAndFamily, string face);

    [DllImport("gdi32.dll")]
    private static extern IntPtr CreateRoundRectRgn(int left, int top, int right, int bottom, int width, int height);

    [DllImport("gdi32.dll")]
    private static extern bool FillRgn(IntPtr dc, IntPtr region, IntPtr brush);

    [DllImport("gdi32.dll")]
    private static extern bool FrameRgn(IntPtr dc, IntPtr region, IntPtr brush, int width, int height);

    [DllImport("user32.dll")]
    private static extern int FillRect(IntPtr dc, ref RECT rect, IntPtr brush);
}
