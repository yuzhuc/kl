using System.Collections.Specialized;
using Avalonia;
using System.Diagnostics;
using System.ComponentModel;
using Avalonia.Animation;
using Avalonia.Animation.Easings;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Media.Transformation;
using Avalonia.Platform.Storage;
using Avalonia.Styling;
using Avalonia.Threading;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Kl.Gui.ViewModels;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private static bool IsSmoke =>
        Environment.GetEnvironmentVariable("KL_GUI_SMOKE_EXIT") == "1";

    private static bool IsCapture =>
        Environment.GetEnvironmentVariable("KL_GUI_CAPTURE") == "1";

    private readonly MainWindowViewModel _viewModel;
    private readonly DispatcherTimer _automationTimer = new() { Interval = TimeSpan.FromSeconds(30) };
    private readonly DispatcherTimer _providerRefreshTimer = new() { Interval = TimeSpan.FromSeconds(30) };
    private readonly DispatcherTimer _moreMenuOpenTimer = new() { Interval = TimeSpan.FromMilliseconds(400) };
    private readonly DispatcherTimer _moreMenuCloseTimer = new() { Interval = TimeSpan.FromMilliseconds(180) };
    private readonly DispatcherTimer _previewCloseTimer = new() { Interval = TimeSpan.FromMilliseconds(140) };
    private readonly DispatcherTimer _previewShowTimer = new() { Interval = TimeSpan.FromMilliseconds(200) };
    private readonly DispatcherTimer _sectionSubmenuCloseTimer = new() { Interval = TimeSpan.FromMilliseconds(180) };
    // Normal priority ticks through history-apply layout; Input starves and freezes the sweep.
    private readonly DispatcherTimer _historyShimmerTimer = new() { Interval = TimeSpan.FromMilliseconds(32) };
    private long _shimmerStartTick = Environment.TickCount64;
    private static readonly string[] UiFonts =
    [
        "Inter, Segoe UI Variable Text, Segoe UI, Microsoft YaHei UI",
        "Segoe UI Variable Text, Segoe UI, Microsoft YaHei UI"
    ];
    private static readonly string[] CodeFonts =
    [
        "Geist Mono, Cascadia Mono, Consolas",
        "JetBrains Mono, Cascadia Mono, Consolas",
        "Cascadia Mono, Consolas"
    ];
    private static readonly FontWeight[] FontWeights =
        [FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold];
    private static readonly string[] ContrastTextKeys =
    [
        "TextPrimary", "TextSecondary", "TextTertiary", "TextCaption",
        "SidebarText", "SidebarTextHover", "SidebarLabel"
    ];
    private readonly Dictionary<(ThemeVariant Variant, string Key), Color> _baseBrushColors = new();
    private SessionItemViewModel? _pinnedDragSession;
    private SessionItemViewModel? _nestedDragSession;
    private WorkspaceItemViewModel? _workspaceDragTarget;
    private Point _pinnedDragOrigin;
    private bool _pinnedDragging;
    private bool _pinnedDragSkipClick;
    private Control? _previewPendingRow;
    private SessionItemViewModel? _previewPendingSession;
    private WorkspaceItemViewModel? _previewPendingWorkspace;
    private bool _previewPendingIsWorkspace;
    private int _dragMode;
    private long _lastRailPointerNavigation;
    private bool _moreMenuPinned;
    private bool _moreMenuHovered;
    private bool _windowActive = true;
    private bool _closeRequestedByShortcut;
    private bool _exiting;

    /// <summary>Set by the app shell when the window should hide to the tray on close.</summary>
    public static bool CloseToTrayEnabled { get; set; }

    private static MainWindowViewModel CreateDefaultViewModel()
    {
        var stateStore = new StateStore();
        var state = stateStore.Load();
        // Apply before constructing the view-model so first-frame labels use the saved language.
        Services.Localization.Apply(state.Language);
        return CreateViewModel(stateStore, state);
    }

    /// <summary>Data-only construction. Runs on a background thread during staged startup.</summary>
    internal static MainWindowViewModel CreateViewModel(StateStore stateStore, AppState state)
    {
        var remoteEndpoint = string.IsNullOrWhiteSpace(state.RemoteCoreEndpoint)
            ? null
            : state.RemoteCoreEndpoint.Trim();
        return new MainWindowViewModel(
            stateStore,
            coreSessionService: new CoreSessionService(new KlClientOptions
            {
                Endpoint = remoteEndpoint,
                Token = ReadRemoteToken(KlDataPaths.Default.RemoteTokenFilePath),
                TlsFingerprint = string.IsNullOrWhiteSpace(state.RemoteCoreTlsFingerprint)
                    ? null
                    : state.RemoteCoreTlsFingerprint.Trim(),
                BackgroundCore = remoteEndpoint is null
                    && Environment.GetEnvironmentVariable("KL_GUI_SMOKE_EXIT") != "1"
            }),
            dispatcher: action => Dispatcher.UIThread.Post(action));
    }

    public MainWindow()
        : this(CreateDefaultViewModel())
    {
    }

    /// <summary>Startup splash observes core readiness through this.</summary>
    internal MainWindowViewModel ViewModel => _viewModel;

    /// <summary>Test seam: builds the shell around an injected view-model.</summary>
    internal MainWindow(MainWindowViewModel viewModel)
    {
        _viewModel = viewModel;
        Services.Localization.Apply(viewModel.LanguageSetting);
        ApplyThemeVariant();
        InitializeComponent();
        PermissionChipButton.AddHandler(PointerPressedEvent, OnPermissionChipPressed, handledEventsToo: true);
        AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: xaml parsed in " + (Environment.TickCount64 - Program.StartTick) + "ms");
        ApplyStartupWindowSize();
        if (IsSmoke || IsCapture)
        {
            ShowActivated = false;
        }
        // Grayscale antialiasing matches the flat Codex look; subpixel AA fringes
        // badly on near-black surfaces.
        TextOptions.SetTextRenderingMode(this, TextRenderingMode.Antialias);
        DataContext = _viewModel;
        if (Application.Current is { } application)
        {
            application.ActualThemeVariantChanged += OnActualThemeVariantChanged;
        }

        SyncEffectiveTheme();
        Services.Localization.LanguageChanged += OnLanguageChanged;
        _viewModel.AttentionRequested += OnAttentionRequested;
        Activated += OnWindowActivated;
        Opened += (_, _) =>
        {
            _accessibleNamesPending = true;
        };
        WatchAccessibleCollections();
        Closed += (_, _) =>
        {
            // The headless tests reuse one application for dozens of windows; every
            // global/fire-and-forget hook has to go or each closed window keeps
            // rebuilding itself while the next test runs.
            UnwatchAccessibleCollections();
            DisposeRightPanelViews();
            CancelSidebarAnimation();
            CancelPanelAnimation();
            foreach (var animation in _sectionAnimations.Values)
            {
                animation.Cancel();
                animation.Dispose();
            }

            _sectionAnimations.Clear();
            _automationTimer.Stop();
            _providerRefreshTimer.Stop();
            _moreMenuOpenTimer.Stop();
            _moreMenuCloseTimer.Stop();
            _previewCloseTimer.Stop();
            _previewShowTimer.Stop();
            _sectionSubmenuCloseTimer.Stop();
            _jumpHighlightTimer.Stop();
            _rulerPreviewCloseTimer.Stop();
            _composerPanelSwitchTimer?.Stop();
            StopComposerCardHeightAnimation();
            StopReasoningSlide();
            Services.Localization.LanguageChanged -= OnLanguageChanged;
            if (Application.Current is { } application)
            {
                application.ActualThemeVariantChanged -= OnActualThemeVariantChanged;
            }

            _viewModel.AttentionRequested -= OnAttentionRequested;
            _viewModel.PropertyChanged -= OnViewModelPropertyChanged;
            _viewModel.PropertyChanged -= OnSettingsPaneChanged;
            _viewModel.PropertyChanged -= OnLazyPagesChanged;
            _viewModel.RightPanelTabs.CollectionChanged -= OnRightPanelTabsChanged;
            _viewModel.Messages.CollectionChanged -= OnMessagesChanged;
        };
        WireComboBoxMenus();

        _viewModel.PropertyChanged += OnSettingsPaneChanged;
        _viewModel.PropertyChanged += OnLazyPagesChanged;
        _viewModel.RightPanelTabs.CollectionChanged += OnRightPanelTabsChanged;
        _providerRefreshTimer.Tick += OnProviderRefreshTimerTick;
        ApplyContentFontResources();
        ApplyAppearanceResources();
        ApplyAccentResources();
        ApplyDiffMarkerResources();
        ApplyPointerCursor();
        ApplyMotionMode();
        _columnResizeCursor = CreateColumnResizeCursor();
        ApplyTerminalPosition();
        if (_viewModel.IsTerminalPanelOpen)
        {
            Dispatcher.UIThread.Post(() => SyncTerminalViews(), DispatcherPriority.Background);
        }
        SidebarPanelBorder.Width = _viewModel.IsSidebarVisible
            ? Math.Clamp(_viewModel.SidebarWidth, SidebarMinWidth, SidebarMaxWidth)
            : 0;
        SidebarPanelBorder.BorderThickness = new Thickness(0, 0, _viewModel.IsSidebarVisible ? 1 : 0, 0);
        _viewModel.Messages.CollectionChanged += OnMessagesChanged;
        RulerStrip.SizeChanged += (_, _) => BuildRulerTicks();
        _rulerPreviewCloseTimer.Tick += (_, _) =>
        {
            _rulerPreviewCloseTimer.Stop();
            HideRulerPreview();
        };
        _jumpHighlightTimer.Tick += (_, _) =>
        {
            _jumpHighlightTimer.Stop();
            _jumpHighlightedItem?.SetJumpHighlighted(false);
            _jumpHighlightedItem = null;
        };
        // The right panel yields to the sidebar: recompute its visible width as the
        // sidebar animates or the window resizes.
        ContentHost.SizeChanged += (_, _) =>
        {
            _paneBaseWidth = ContentHost.Bounds.Width + CurrentSidebarWidth();
            ReapplyPaneWidths();
        };
        TranscriptScroller.ScrollChanged += OnTranscriptScrollChanged;
        _historyShimmerTimer.Tick += (_, _) => SweepHistoryShimmer();
        PropertyChanged += (_, e) =>
        {
            if (e.Property == IsVisibleProperty || e.Property == WindowStateProperty)
            {
                UpdateShimmerTimer();
            }
        };
        UpdateShimmerTimer();

        TranscriptScroller.GotFocus += (_, _) => { UpdateFocusRing(); UpdateScrollbarVisibility(); };
        TranscriptScroller.LostFocus += (_, _) => { UpdateFocusRing(); UpdateScrollbarVisibility(); };
        TranscriptScroller.PointerEntered += (_, _) => UpdateScrollbarVisibility();
        TranscriptScroller.PointerExited += (_, _) => UpdateScrollbarVisibility();
        foreach (var item in _viewModel.Messages)
        {
            item.PropertyChanged += OnMessagePropertyChanged;
        }
        _automationTimer.Tick += OnAutomationTimerTick;
        _automationTimer.Start();

        _viewModel.PropertyChanged += OnViewModelPropertyChanged;
        // Codex keeps the settings column at a fixed, centred width instead of
        // letting it stretch edge to edge on wide windows.

        DragDrop.SetAllowDrop(ComposerCard, true);
        ComposerCard.AddHandler(DragDrop.DragOverEvent, OnComposerDragOver,
            RoutingStrategies.Bubble, handledEventsToo: true);
        ComposerCard.AddHandler(DragDrop.DropEvent, OnComposerDrop,
            RoutingStrategies.Bubble, handledEventsToo: true);
        _moreMenuOpenTimer.Tick += OnMoreMenuOpenTimerTick;
        _moreMenuCloseTimer.Tick += OnMoreMenuCloseTimerTick;
        _previewCloseTimer.Tick += OnPreviewCloseTimerTick;
        _previewShowTimer.Tick += OnPreviewShowTimerTick;
        _sectionSubmenuCloseTimer.Tick += (_, _) =>
        {
            _sectionSubmenuCloseTimer.Stop();
            ProjectSectionSubmenuCard.IsVisible = false;
        };
        AddHandler(PointerWheelChangedEvent, OnWindowPointerWheelChanged, RoutingStrategies.Tunnel);
        AddHandler(PointerPressedEvent, OnPinnedDragPressed, RoutingStrategies.Tunnel, handledEventsToo: true);
        AddHandler(PointerMovedEvent, OnPinnedDragMoved, RoutingStrategies.Tunnel, handledEventsToo: true);
        AddHandler(PointerReleasedEvent, OnPinnedDragReleased, RoutingStrategies.Tunnel, handledEventsToo: true);
        // App shortcuts win over focused controls (the terminal consumes every Ctrl+letter).
        AddHandler(KeyDownEvent, OnWindowShortcutTunnel, RoutingStrategies.Tunnel, handledEventsToo: true);
        ConfigureRailPointerNavigation();

        if (!IsSmoke && !IsCapture)
        {
            ConfigureEndToEndHooks();
        }

        // Release smoke opens the real packaged window, then closes it without input.
        if (IsSmoke && !IsCapture)
        {
            DispatcherTimer.RunOnce(Close, TimeSpan.FromMilliseconds(1500));
        }

        if (IsCapture)
        {
            ConfigureCaptureSurface();
        }
        AppLog.Write(KlDataPaths.Default.HomeDirectory, "startup: window wired in " + (Environment.TickCount64 - Program.StartTick) + "ms");
    }

    // Screenshot runs open the requested surface without activating the window.
    private void ConfigureCaptureSurface()
    {
        var surface = Environment.GetEnvironmentVariable("KL_GUI_CAPTURE_SURFACE");
        var closeAfterCapture = Environment.GetEnvironmentVariable("KL_GUI_CAPTURE_CLOSE_MS");
        if (int.TryParse(closeAfterCapture, out var closeMilliseconds) && closeMilliseconds > 0)
        {
            DispatcherTimer.RunOnce(Close, TimeSpan.FromMilliseconds(closeMilliseconds));
        }

        DispatcherTimer.RunOnce(() =>
        {
            switch (surface)
            {
                case "settings":
                    _viewModel.OpenSettings(SettingsPane.General);
                    break;
                case "palette":
                    _viewModel.OpenSearchPalette();
                    break;
                case "terminal":
                    _viewModel.SetTerminalPosition("right");
                    _viewModel.IsTerminalPanelOpen = true;
                    _viewModel.OpenTerminalTab();
                    break;
                case "browser":
                    _viewModel.SetTerminalPosition("right");
                    _viewModel.IsTerminalPanelOpen = true;
                    break;
                case "terminal-start":
                    _viewModel.SetTerminalPosition("right");
                    _viewModel.IsTerminalPanelOpen = true;
                    _viewModel.OpenTerminalTab();
                    break;
            }
        }, TimeSpan.FromMilliseconds(1200));
    }

    private void ConfigureEndToEndHooks()
    {
        // Test hook: open the command palette with a query (IME-safe verification).
        var e2ePalette = Environment.GetEnvironmentVariable("KL_GUI_E2E_PALETTE");
        if (!string.IsNullOrEmpty(e2ePalette))
        {
            DispatcherTimer.RunOnce(() =>
            {
                Activate();
                _viewModel.OpenSearchPalette();
                _viewModel.PaletteQuery = e2ePalette;
                PaletteSearchBox.CaretIndex = e2ePalette.Length;
                PaletteSearchBox.Focus();
            }, TimeSpan.FromMilliseconds(1200));
        }

        // Test hook: preload composer text (and the caret) for the "/"/"@" menus.
        var e2eComposer = Environment.GetEnvironmentVariable("KL_GUI_E2E_COMPOSER");
        if (!string.IsNullOrEmpty(e2eComposer))
        {
            DispatcherTimer.RunOnce(() =>
            {
                Activate();
                var box = _viewModel.HasConversation ? ChatComposerBox : HeroComposerBox;
                box.Text = e2eComposer;
                box.CaretIndex = e2eComposer.Length;
                box.Focus();
                RefreshComposerSuggestions(box);
            }, TimeSpan.FromMilliseconds(900));
        }
    }

    /// <summary>
    /// Same rule as the Codex desktop window: 85% × 80% of the work area,
    /// capped at 1280 × 820, and never below this layout's minimum.
    /// </summary>
    private void ApplyStartupWindowSize()
    {
        if (Screens.Primary is not { } screen)
        {
            return;
        }

        var scale = screen.Scaling <= 0 ? 1 : screen.Scaling;
        Width = Math.Max(MinWidth, Math.Min(1280, Math.Round(0.85 * screen.WorkingArea.Width / scale)));
        Height = Math.Max(MinHeight, Math.Min(820, Math.Round(0.8 * screen.WorkingArea.Height / scale)));
    }

    private void FocusComposer()
    {
        Dispatcher.UIThread.Post(() =>
        {
            if (!_viewModel.IsChatPage)
            {
                return;
            }
            if (_viewModel.IsEmpty)
            {
                HeroComposerBox.Focus();
            }
            else
            {
                ChatComposerBox.Focus();
            }
        }, DispatcherPriority.Background);
    }

    // ---- Codex-style frameless title bar ---------------------------------

    private void OnTitleBarPointerPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (!eventArgs.GetCurrentPoint(this).Properties.IsLeftButtonPressed)
        {
            return;
        }

        // Tabs, menus and caption buttons handle their own clicks.
        if (eventArgs.Source is Visual source
            && (source is Button || source.GetVisualAncestors().OfType<Button>().Any()))
        {
            return;
        }

        try
        {
            BeginMoveDrag(eventArgs);
        }
        catch (InvalidOperationException)
        {
            // The window manager rejected the drag (e.g. during a state change).
        }
    }

    private void OnTitleBarDoubleTapped(object? sender, Avalonia.Input.TappedEventArgs eventArgs)
    {
        ToggleWindowState();
        eventArgs.Handled = true;
    }

    private void OnAttentionRequested(AttentionKind kind, bool sound)
    {
        Dispatcher.UIThread.Post(() =>
        {
            if (kind == AttentionKind.Approval)
            {
                if (!_viewModel.ApprovalNotifications || _windowActive)
                {
                    return;
                }
            }
            else if (kind == AttentionKind.Question)
            {
                if (!_viewModel.QuestionNotifications || _windowActive)
                {
                    return;
                }
            }
            else if (kind == AttentionKind.Automation)
            {
                if (!_viewModel.AutomationNotifications || _windowActive)
                {
                    return;
                }
            }
            else
            {
                var mode = _viewModel.TurnNotificationMode;
                if (mode == "never" || (mode == "unfocused" && _windowActive))
                {
                    return;
                }
            }

            NotificationEffects.Attention(
                TryGetPlatformHandle()?.Handle ?? 0,
                sound && _viewModel.NotificationSound);
        });
    }

    internal void OnConfirmCloseClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.CloseCloseConfirm();
        if (CloseToTrayEnabled)
        {
            Hide();
            return;
        }
        Close();
    }

    /// <summary>Shuts the background core down and ends the UI process.</summary>
    public async Task ExitBackgroundAsync()
    {
        if (_exiting)
        {
            return;
        }
        _exiting = true;
        StopShellTimers();
        try
        {
            if (_viewModel.IsBusy)
            {
                await _viewModel.CancelAsync();
            }
            await _viewModel.ShutdownCoreAsync();
        }
        catch (Exception)
        {
            // The core may already be gone; still close the UI.
        }
        await _viewModel.ShutdownAsync();
        if (Application.Current?.ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.Shutdown();
        }
        else
        {
            Close();
        }
    }

    private void StopShellTimers()
    {
        _automationTimer.Stop();
        _providerRefreshTimer.Stop();
    }

    /// <summary>The shimmer only repaints while the skeleton is on screen; idle
    /// and tray-hidden windows must not keep a 30fps timer alive.</summary>
    private void UpdateShimmerTimer()
    {
        var needed = _viewModel.ShowHistorySkeleton
            && IsVisible
            && WindowState != WindowState.Minimized;
        if (needed && !_historyShimmerTimer.IsEnabled)
        {
            SweepHistoryShimmer();
            _historyShimmerTimer.Start();
        }
        else if (!needed && _historyShimmerTimer.IsEnabled)
        {
            _historyShimmerTimer.Stop();
        }
    }

    // shortcut: shimmer gradient core is hardcoded dark (#28282A); add theme Color resources when light theme is sampled.
    private void SweepHistoryShimmer()
    {
        SweepShimmer(HistoryShimmerBar1);
        SweepShimmer(HistoryShimmerBar2);
    }

    // Canvas.Left alone drives arrange; the compositor repaints arranged visuals every frame.
    private void SweepShimmer(Border shimmer)
    {
        var elapsed = (Environment.TickCount64 - _shimmerStartTick) % 1600;
        Canvas.SetLeft(shimmer, -170 + elapsed / 1600.0 * 500);
    }

    internal void OnCancelCloseClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseCloseConfirm();

    private void OnMinimizeClicked(object? sender, RoutedEventArgs eventArgs) =>
        WindowState = WindowState.Minimized;

    private void OnMaximizeClicked(object? sender, RoutedEventArgs eventArgs) =>
        ToggleWindowState();

    private void OnCloseWindowClicked(object? sender, RoutedEventArgs eventArgs) => Close();

    private void ToggleWindowState()
    {
        WindowState = WindowState == WindowState.Maximized
            ? WindowState.Normal
            : WindowState.Maximized;
        UpdateMaximizeGlyph();
    }

    private void UpdateMaximizeGlyph()
    {
        if (this.FindControl<Avalonia.Controls.Shapes.Path>("MaximizeGlyph") is not { } glyph)
        {
            return;
        }

        glyph.Data = StreamGeometry.Parse(WindowState == WindowState.Maximized
            ? "M8 4H20V16 M4 8H16V20H4Z"
            : "M4 4H20V20H4Z");
    }

    private void OnToggleSidebarClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SetSidebarVisible(!_viewModel.IsSidebarVisible);

    private void OnProductMenuClicked(object? sender, RoutedEventArgs eventArgs) =>
        TogglePopup(ProductMenuPopup);

    internal void OnChatModeMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.SetInteractionMode(workMode: false);
        ClosePopup(ProductMenuPopup);
    }

    internal void OnWorkModeMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.SetInteractionMode(workMode: true);
        ClosePopup(ProductMenuPopup);
    }

    internal void OnToggleSearchClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.ToggleSearch();
        if (_viewModel.IsSearchVisible)
        {
            Dispatcher.UIThread.Post(() =>
            {
                SearchBox.Focus();
                SearchBox.SelectAll();
            }, DispatcherPriority.Background);
        }
    }

    private void OnToggleRecentClicked(object? sender, RoutedEventArgs eventArgs) =>
        AnimateSection(RecentItemsControl, _viewModel.IsRecentExpanded, _viewModel.ToggleRecent);

    private void OnTogglePinnedSectionClicked(object? sender, RoutedEventArgs eventArgs) =>
        AnimateSection(PinnedItemsControl, _viewModel.IsPinnedExpanded, _viewModel.TogglePinned);

    /// <summary>
    /// Collapses or expands a sidebar list with a 160ms height ease. A collapse
    /// animates while the list is still visible, then commits the toggle; an
    /// expansion measures the list, then grows it from zero.
    /// </summary>
    private async void AnimateSection(Control? list, bool expanded, Action toggle)
    {
        if (list is null || _viewModel.ReduceMotion)
        {
            toggle();
            return;
        }

        if (_sectionAnimations.Remove(list, out var previous))
        {
            previous.Cancel();
            previous.Dispose();
        }

        var cancellation = new CancellationTokenSource();
        _sectionAnimations[list] = cancellation;
        try
        {
            if (expanded)
            {
                var start = list.Bounds.Height;
                if (start > 0)
                {
                    list.ClipToBounds = true;
                    await AnimateHeightAsync(list, start, 0, cancellation.Token);
                }

                toggle();
            }
            else
            {
                toggle();
                list.Measure(new Size(
                    SidebarPanelBorder.Width > 0 ? SidebarPanelBorder.Width : 240,
                    double.PositiveInfinity));
                var target = list.DesiredSize.Height;
                if (target > 0)
                {
                    list.Height = 0;
                    list.ClipToBounds = true;
                    await AnimateHeightAsync(list, 0, target, cancellation.Token);
                }
            }
        }
        catch (OperationCanceledException)
        {
            // Superseded by a newer toggle.
        }
        finally
        {
            list.Height = double.NaN;
            if (_sectionAnimations.TryGetValue(list, out var current) && ReferenceEquals(current, cancellation))
            {
                _sectionAnimations.Remove(list);
                cancellation.Dispose();
            }
        }
    }

    private static Task AnimateHeightAsync(
        Control list,
        double from,
        double to,
        CancellationToken cancellationToken) =>
        Tween.RunAsync(from, to, 160, height => list.Height = height, cancellationToken);
}
