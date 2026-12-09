using System.Collections.Specialized;
using Avalonia;
using System.Diagnostics;
using System.ComponentModel;
using Avalonia.Animation;
using Avalonia.Animation.Easings;
using Avalonia.Controls;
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
using Kl.Gui.Controls;
using Kl.Gui.Services;
using Kl.Gui.ViewModels;
using Kl.Gui.Views;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private void OnToggleTerminalClicked(object? sender, RoutedEventArgs eventArgs) =>
        ToggleTerminalFromAnyPage();

    private void ToggleTerminalFromAnyPage()
    {
        if (!_viewModel.IsChatPage || _viewModel.IsSettingsOpen)
        {
            _viewModel.CloseSettings();
            _viewModel.Navigate(AppSection.Chat);
            if (!_viewModel.IsTerminalPanelOpen)
            {
                _viewModel.ToggleTerminalPanel();
            }

            return;
        }

        _viewModel.ToggleTerminalPanel();
    }

    internal void OnTerminalPositionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string position })
        {
            _viewModel.SetTerminalPosition(position);
        }
    }

    private readonly Dictionary<TerminalTabViewModel, TerminalView> _terminalViews = [];
    private readonly Dictionary<TerminalTabViewModel, string> _terminalViewShells = [];
    private readonly Dictionary<BrowserTabViewModel, BrowserTabView> _browserViews = [];

    private TerminalView? ActiveTerminalView =>
        _viewModel.ActiveTerminalTab is { } tab && _terminalViews.TryGetValue(tab, out var view)
            ? view
            : null;

    private void OnRightPanelTabsChanged(object? sender, NotifyCollectionChangedEventArgs eventArgs) =>
        SyncRightPanelViews();

    private void OnTerminalClearClicked(object? sender, RoutedEventArgs eventArgs) =>
        ActiveTerminalView?.Clear();

    private void OnTerminalCopyClicked(object? sender, RoutedEventArgs eventArgs) =>
        ActiveTerminalView?.CopySelectionOrAll();

    private void OnTerminalRestartClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.ActiveTerminalTab is { } tab)
        {
            SyncTerminalViews(tab);
        }
    }

    private void OnNewPanelTabClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenBrowserTab();

    private void OnNewTerminalTabClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenTerminalTab();

    private void OnPanelTabClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: RightPanelTabViewModel tab })
        {
            _viewModel.ActivateRightPanelTab(tab);
        }
    }

    private void OnPanelTabCloseClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: RightPanelTabViewModel tab })
        {
            eventArgs.Handled = true;
            _viewModel.CloseRightPanelTab(tab);
        }
    }

    private void OnTerminalShellClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Control { Tag: string shell })
        {
            return;
        }

        var shellChanged = _viewModel.ActiveTerminalTab?.Shell != shell;
        var defaultMatched = _viewModel.TerminalShell == shell;
        _viewModel.SetActiveTerminalShell(shell);
        // A default-shell change restarts the view through TerminalShellIndex; same-default picks need this.
        if (shellChanged && defaultMatched && _viewModel.IsTerminalPanelOpen)
        {
            SyncTerminalViews(_viewModel.ActiveTerminalTab);
        }
    }

    private void OnToggleRightPanelClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ToggleRightPanel();

    private void SyncRightPanelViews(TerminalTabViewModel? restart = null)
    {
        SyncTerminalViews(restart);
        SyncBrowserViews();
        SyncBrowserSurface();
    }

    private void SyncTerminalViews(TerminalTabViewModel? restart = null)
    {
        var terminals = _viewModel.RightPanelTabs.OfType<TerminalTabViewModel>().ToList();
        if (terminals.Count == 0)
        {
            DisposeTerminalViews();
            return;
        }

        var live = new HashSet<TerminalTabViewModel>(terminals);
        foreach (var pair in _terminalViews.Where(pair => !live.Contains(pair.Key)).ToList())
        {
            pair.Value.Dispose();
            TerminalHost.Children.Remove(pair.Value);
            _terminalViews.Remove(pair.Key);
            _terminalViewShells.Remove(pair.Key);
        }

        foreach (var tab in terminals)
        {
            if (!_terminalViews.TryGetValue(tab, out var view))
            {
                view = new TerminalView();
                _terminalViews[tab] = view;
                _terminalViewShells[tab] = tab.Shell;
                TerminalHost.Children.Add(view);
                StartTerminalView(view, tab);
            }
            else if (ReferenceEquals(restart, tab) || _terminalViewShells[tab] != tab.Shell)
            {
                _terminalViewShells[tab] = tab.Shell;
                StartTerminalView(view, tab, forceRestart: true);
            }

            view.IsVisible = ReferenceEquals(tab, _viewModel.ActiveTerminalTab);
        }

        if (_viewModel.IsTerminalPanelOpen && ActiveTerminalView is { } active)
        {
            Dispatcher.UIThread.Post(() => active.Focus(), DispatcherPriority.Background);
        }
    }

    private void SyncBrowserViews()
    {
        var browsers = _viewModel.RightPanelTabs.OfType<BrowserTabViewModel>().ToList();
        var live = new HashSet<BrowserTabViewModel>(browsers);
        foreach (var pair in _browserViews.Where(pair => !live.Contains(pair.Key)).ToList())
        {
            pair.Value.Close();
            BrowserHost.Children.Remove(pair.Value);
            _browserViews.Remove(pair.Key);
        }

        foreach (var tab in browsers)
        {
            if (!_browserViews.TryGetValue(tab, out var view))
            {
                view = new BrowserTabView(tab, () => _viewModel.WorkspacePath, () => _viewModel.OpenTerminalTab());
                _browserViews[tab] = view;
                BrowserHost.Children.Add(view);
            }

            view.IsVisible = ReferenceEquals(tab, _viewModel.ActiveRightPanelTab);
        }
    }

    /// <summary>WebView2 is a native child window, so it must hide under in-window overlays.</summary>
    private void SyncBrowserSurface()
    {
        BrowserHost.IsVisible = _viewModel.IsTerminalPanelOpen
            && _viewModel.IsChatPage
            && _viewModel.IsBrowserTabActive
            && !_viewModel.IsSearchPaletteOpen
            && !_viewModel.IsModalDialogOpen
            && !_viewModel.IsSettingsOpen;
        foreach (var pair in _browserViews)
        {
            pair.Value.SetShown(BrowserHost.IsVisible
                && ReferenceEquals(pair.Key, _viewModel.ActiveRightPanelTab));
        }
    }

    private void StartTerminalView(TerminalView view, TerminalTabViewModel tab, bool forceRestart = false)
    {
        if (!forceRestart && view.IsRunning)
        {
            return;
        }

        var cwd = Directory.Exists(_viewModel.WorkspacePath)
            ? _viewModel.WorkspacePath
            : Environment.CurrentDirectory;
        view.Start(tab.Shell, cwd);
    }

    private void DisposeTerminalViews()
    {
        foreach (var view in _terminalViews.Values)
        {
            view.Dispose();
        }

        _terminalViews.Clear();
        _terminalViewShells.Clear();
        TerminalHost.Children.Clear();
    }

    internal void DisposeRightPanelViews()
    {
        CancelPanelAnimation();
        DisposeTerminalViews();
        foreach (var view in _browserViews.Values)
        {
            view.Close();
        }

        _browserViews.Clear();
        BrowserHost.Children.Clear();
    }

    private void ApplyTerminalPosition(bool setExtent = true)
    {
        if (TerminalPanelBorder is null || TerminalSplitter is null)
        {
            return;
        }

        CancelPanelAnimation();
        SyncPanelVisibility();
        var size = _viewModel.TerminalPanelSize;
        if (_viewModel.IsTerminalRight)
        {
            Grid.SetRow(TerminalSplitter, 0);
            Grid.SetRowSpan(TerminalSplitter, 5);
            Grid.SetColumn(TerminalSplitter, 1);
            Grid.SetColumnSpan(TerminalSplitter, 1);
            TerminalSplitter.Width = TerminalSplitterHitSize;
            TerminalSplitter.Height = double.NaN;
            TerminalSplitter.Margin = new Thickness(-2, 0, 0, 0);
            TerminalSplitterLine.Width = 1;
            TerminalSplitterLine.Height = double.NaN;
            TerminalSplitterLine.HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Center;
            TerminalSplitterLine.VerticalAlignment = Avalonia.Layout.VerticalAlignment.Stretch;

            Grid.SetRow(TerminalPanelBorder, 0);
            Grid.SetRowSpan(TerminalPanelBorder, 5);
            Grid.SetColumn(TerminalPanelBorder, 2);
            Grid.SetColumnSpan(TerminalPanelBorder, 1);
            if (setExtent)
            {
                SetPanelExtent(_viewModel.IsTerminalPanelOpen ? size : 0);
            }
            return;
        }

        Grid.SetRow(TerminalSplitter, 2);
        Grid.SetRowSpan(TerminalSplitter, 1);
        Grid.SetColumn(TerminalSplitter, 0);
        Grid.SetColumnSpan(TerminalSplitter, 1);
        TerminalSplitter.Width = double.NaN;
        TerminalSplitter.Height = TerminalSplitterHitSize;
        TerminalSplitter.Margin = new Thickness(0, -2, 0, 0);
        TerminalSplitterLine.Width = double.NaN;
        TerminalSplitterLine.Height = 1;
        TerminalSplitterLine.HorizontalAlignment = Avalonia.Layout.HorizontalAlignment.Stretch;
        TerminalSplitterLine.VerticalAlignment = Avalonia.Layout.VerticalAlignment.Center;

        Grid.SetRow(TerminalPanelBorder, 3);
        Grid.SetRowSpan(TerminalPanelBorder, 1);
        Grid.SetColumn(TerminalPanelBorder, 0);
        Grid.SetColumnSpan(TerminalPanelBorder, 1);
        if (setExtent)
        {
            SetPanelExtent(_viewModel.IsTerminalPanelOpen ? size : 0);
        }
    }

    private CancellationTokenSource? _panelAnimationCts;
    private bool _rightPanePriority;
    private double _paneBaseWidth;
    private const double PanelAnimationDurationMilliseconds = 320;
    private const double TerminalSplitterHitSize = 12;
    private const double ChatPageEndMargin = 3;
    // Codex's right-panel width module keeps max(320, workspace - 352), so the
    // middle column always gets 352 whichever side is being dragged.
    private const double ChatMinWidth = 352;

    private void SyncPanelVisibility()
    {
        // The hit area stays at the edge even while closed, like the left sidebar,
        // so a closed panel can be pulled back out. The line itself only shows on
        // hover or while open, matching Codex.
        TerminalSplitter.IsVisible = _viewModel.CanUseLocalTerminal;
        var visible = _viewModel.IsTerminalPanelOpen
            || _panelAnimationCts is not null
            || ReadPanelExtent() > 0.5;
        TerminalPanelBorder.IsVisible = visible;
        TerminalSplitter.Classes.Set("panel-open", visible);
        // Hide the line itself when closed; transparency can leave a stale 1px
        // layer after the window is hidden to tray and shown again.
        TerminalSplitterLine.IsVisible = visible;
        // A zero-width panel still paints a 1px border; only show it while open.
        TerminalPanelBorder.BorderThickness = TerminalPanelBorder.IsVisible
            ? _viewModel.IsTerminalRight
                ? new Thickness(1, 0, 0, 0)
                : new Thickness(0, 1, 0, 0)
            : default;
    }

    private double ReadPanelExtent()
    {
        var extent = _viewModel.IsTerminalRight
            ? TerminalPanelBorder.Width
            : TerminalPanelBorder.Height;
        return double.IsNaN(extent) ? 0 : extent;
    }

    private void SetPanelExtent(double extent)
    {
        if (_viewModel.IsTerminalRight)
        {
            TerminalPanelBorder.Width = Math.Min(extent, AvailablePanelExtent());
            TerminalPanelBorder.Height = double.NaN;
            return;
        }

        TerminalPanelBorder.Width = double.NaN;
        TerminalPanelBorder.Height = extent;
    }

    /// <summary>
    /// Width the right panel may occupy: everything in the content area after the
    /// sidebar, minus the chat page's end margin and the splitter. Like Codex, the
    /// right pane shrinks instead of overflowing the window.
    /// </summary>
    private double AvailablePanelExtent()
    {
        if (!_viewModel.IsTerminalRight || ContentHost.Bounds.Width <= 0)
        {
            return MainWindowViewModel.TerminalPanelMaxSize;
        }

        return Math.Max(0, ContentHost.Bounds.Width - ChatPageEndMargin
            - TerminalSplitterHitSize - ChatMinWidth);
    }

    private double CurrentSidebarWidth()
    {
        if (!_viewModel.IsSidebarVisible)
        {
            return 0;
        }

        var width = SidebarPanelBorder.Width;
        return double.IsNaN(width)
            ? Math.Clamp(_viewModel.SidebarWidth, SidebarMinWidth, SidebarMaxWidth)
            : width;
    }

    /// <summary>Content width when the sidebar is 0 wide; the pane budget stays stable.</summary>
    private double PaneBaseWidth() =>
        _paneBaseWidth > 0
            ? _paneBaseWidth
            : ContentHost.Bounds.Width + CurrentSidebarWidth();

    /// <summary>
    /// Shrinks the sidebar visually (never its saved width) until the right panel
    /// fits next to the reserved middle column. Returns the panel width that fits.
    /// </summary>
    private double SqueezeSidebarForPanel(double panelExtent)
    {
        var baseWidth = PaneBaseWidth();
        if (baseWidth <= 0)
        {
            return panelExtent;
        }

        var savedLeft = Math.Clamp(_viewModel.SidebarWidth, SidebarMinWidth, SidebarMaxWidth);
        var left = _viewModel.IsSidebarVisible
            ? Math.Clamp(
                Math.Min(savedLeft, baseWidth - panelExtent - ChatPageEndMargin
                    - TerminalSplitterHitSize - ChatMinWidth),
                SidebarMinWidth,
                savedLeft)
            : 0.0;
        if (_viewModel.IsSidebarVisible && !_sidebarDragging && !_sidebarAnimating)
        {
            SidebarPanelBorder.Width = left;
        }

        return Math.Min(panelExtent, Math.Max(0, baseWidth - left - ChatPageEndMargin
            - TerminalSplitterHitSize - ChatMinWidth));
    }

    private void ReapplyPaneWidths()
    {
        if (_terminalSplitterDragging || _panelAnimationCts is not null)
        {
            return;
        }

        if (!_viewModel.IsTerminalRight)
        {
            // A bottom panel does not compete for width; give the sidebar its saved size.
            if (_viewModel.IsSidebarVisible && !_sidebarDragging && !_sidebarAnimating)
            {
                SidebarPanelBorder.Width = Math.Clamp(
                    _viewModel.SidebarWidth, SidebarMinWidth, SidebarMaxWidth);
            }

            return;
        }

        var baseWidth = PaneBaseWidth();
        if (baseWidth <= 0)
        {
            return;
        }

        var savedLeft = Math.Clamp(_viewModel.SidebarWidth, SidebarMinWidth, SidebarMaxWidth);
        var leftMin = _viewModel.IsSidebarVisible ? SidebarMinWidth : 0.0;
        var savedRight = _viewModel.TerminalPanelSize;
        var open = _viewModel.IsTerminalPanelOpen && _viewModel.CanUseLocalTerminal;
        var gutter = ChatPageEndMargin + TerminalSplitterHitSize + ChatMinWidth;

        if (_rightPanePriority && open)
        {
            var left = _viewModel.IsSidebarVisible
                ? Math.Clamp(
                    Math.Min(savedLeft, baseWidth - savedRight - gutter), leftMin, savedLeft)
                : 0.0;
            if (_viewModel.IsSidebarVisible && !_sidebarDragging && !_sidebarAnimating)
            {
                SidebarPanelBorder.Width = left;
            }

            TerminalPanelBorder.Width = Math.Min(savedRight, Math.Max(0, baseWidth - left - gutter));
            TerminalPanelBorder.Height = double.NaN;
            return;
        }

        var visibleLeft = _viewModel.IsSidebarVisible ? savedLeft : 0.0;
        if (_viewModel.IsSidebarVisible && !_sidebarDragging && !_sidebarAnimating)
        {
            SidebarPanelBorder.Width = visibleLeft;
        }

        TerminalPanelBorder.Width = open
            ? Math.Min(savedRight, Math.Max(0, baseWidth - CurrentSidebarWidth() - gutter))
            : 0;
        TerminalPanelBorder.Height = double.NaN;
    }

    /// <summary>Codex-style slide: the panel column tweens open/closed instead of popping.</summary>
    private void AnimateTerminalPanel(bool open)
    {
        if (TerminalPanelBorder is null || TerminalSplitter is null)
        {
            return;
        }

        ClearResizeCursors();
        var current = ReadPanelExtent();
        CancelPanelAnimation();
        ApplyTerminalPosition(setExtent: false);
        SetPanelExtent(current);

        var target = open
            ? Math.Max(_terminalOpenTarget ?? _viewModel.TerminalPanelSize,
                _viewModel.TerminalPanelMinExtent)
            : 0;
        _terminalOpenTarget = null;
        SyncPanelVisibility();

        if (_viewModel.ReduceMotion || Math.Abs(current - target) < 0.5)
        {
            SetPanelExtent(target);
            SyncPanelVisibility();
            ReapplyPaneWidths();
            return;
        }

        _ = AnimatePanelExtentAsync(current, target);
    }

    private async Task AnimatePanelExtentAsync(double from, double to)
    {
        var cts = new CancellationTokenSource();
        _panelAnimationCts = cts;
        if (!_terminalSplitterDragging && !TerminalSplitter.IsPointerOver)
        {
            TerminalSplitter.Classes.Set("suppress-hover", true);
        }
        var stopwatch = Stopwatch.StartNew();
        try
        {
            while (!cts.IsCancellationRequested)
            {
                var progress = Math.Min(
                    1, stopwatch.Elapsed.TotalMilliseconds / PanelAnimationDurationMilliseconds);
                var eased = 1 - Math.Pow(1 - progress, 3);
                SetPanelExtent(from + ((to - from) * eased));
                if (progress >= 1)
                {
                    break;
                }

                await Task.Delay(10, cts.Token);
            }

            if (!cts.IsCancellationRequested)
            {
                SetPanelExtent(to);
            }
        }
        catch (OperationCanceledException)
        {
            // Superseded by a newer animation; it continues from the current extent.
        }
        finally
        {
            if (ReferenceEquals(_panelAnimationCts, cts))
            {
                _panelAnimationCts = null;
                if (!cts.IsCancellationRequested)
                {
                    ReapplyPaneWidths();
                    // Sync after clearing the token: the start-of-animation sync
                    // made the splitter line visible and only this hides it again.
                    SyncPanelVisibility();
                }
            }

            cts.Dispose();
        }
    }

    private void CancelPanelAnimation()
    {
        _panelAnimationCts?.Cancel();
        _panelAnimationCts = null;
    }

    private bool _terminalSplitterDragging;
    private double _terminalDragStartExtent;
    private Point _terminalDragStartPoint;
    private double? _terminalOpenTarget;
    private double? _terminalDragIntent;

    private void OnTerminalSplitterPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (!_viewModel.CanUseLocalTerminal
            || !eventArgs.GetCurrentPoint(this).Properties.IsLeftButtonPressed)
        {
            return;
        }

        _rightPanePriority = true;
        CancelPanelAnimation();
        _terminalDragIntent = _viewModel.TerminalPanelSize;
        var extent = ReadPanelExtent();
        if (!_viewModel.IsTerminalPanelOpen && extent > 0.5)
        {
            // Grabbing a closing panel keeps it open from its visible extent; the
            // drag owns the extent, so the reopen must not start an animation.
            _terminalOpenTarget = extent;
            _viewModel.IsTerminalPanelOpen = true;
            CancelPanelAnimation();
            SetPanelExtent(extent);
        }

        _terminalDragStartExtent = ReadPanelExtent();
        _terminalDragStartPoint = eventArgs.GetPosition(this);
        _terminalSplitterDragging = true;
        eventArgs.Pointer.Capture(TerminalSplitter);
        eventArgs.Handled = true;
    }

    private void OnTerminalSplitterMoved(object? sender, PointerEventArgs eventArgs)
    {
        if (sender is Control handle)
        {
            handle.Cursor = _viewModel.IsTerminalRight ? ColumnResizeCursor() : RowResizeCursor;
            handle.Classes.Set("suppress-hover", false);
        }

        if (!_terminalSplitterDragging
            || !_viewModel.CanUseLocalTerminal
            || !eventArgs.GetCurrentPoint(this).Properties.IsLeftButtonPressed)
        {
            return;
        }

        // Anchor the drag to its starting extent so grabbing mid-animation cannot jump.
        var point = eventArgs.GetPosition(this);
        var delta = _viewModel.IsTerminalRight
            ? _terminalDragStartPoint.X - point.X
            : point.Y - _terminalDragStartPoint.Y;
        var pointerExtent = _terminalDragStartExtent + delta;
        var threshold = _viewModel.TerminalPanelMinExtent * 0.5;
        if (_viewModel.IsTerminalPanelOpen)
        {
            if (pointerExtent < threshold)
            {
                // Past the collapse distance the panel closes while the pointer is down.
                _viewModel.IsTerminalPanelOpen = false;
            }
            else if (_panelAnimationCts is null)
            {
                var intent = Math.Clamp(pointerExtent,
                    _viewModel.TerminalPanelMinExtent,
                    MainWindowViewModel.TerminalPanelMaxSize);
                _terminalDragIntent = intent;
                if (_viewModel.IsTerminalRight)
                {
                    TerminalPanelBorder.Width = SqueezeSidebarForPanel(intent);
                    TerminalPanelBorder.Height = double.NaN;
                }
                else
                {
                    SetPanelExtent(intent);
                }
            }
        }
        else if (pointerExtent >= threshold)
        {
            // Pulling a closed panel out lands at the drag point, at least the minimum.
            var intent = Math.Clamp(pointerExtent,
                _viewModel.TerminalPanelMinExtent,
                MainWindowViewModel.TerminalPanelMaxSize);
            _terminalDragIntent = intent;
            _terminalOpenTarget = _viewModel.IsTerminalRight
                ? SqueezeSidebarForPanel(intent)
                : intent;
            _viewModel.IsTerminalPanelOpen = true;
        }

        eventArgs.Handled = true;
    }

    private void OnTerminalSplitterEntered(object? sender, PointerEventArgs eventArgs)
    {
        // Hover reveal, like Codex: the line itself is hidden while closed.
        if (!_viewModel.IsTerminalPanelOpen)
        {
            TerminalSplitterLine.IsVisible = true;
        }
    }

    private void OnTerminalSplitterExited(object? sender, PointerEventArgs eventArgs)
    {
        if (sender is Control handle)
        {
            handle.Cursor = Cursor.Default;
        }

        if (!_viewModel.IsTerminalPanelOpen && !_terminalSplitterDragging)
        {
            TerminalSplitterLine.IsVisible = false;
        }
    }

    private void OnTerminalSplitterReleased(object? sender, PointerReleasedEventArgs eventArgs)
    {
        if (!_terminalSplitterDragging)
        {
            return;
        }

        FinishTerminalSplitterDrag();
        eventArgs.Handled = true;
    }

    private void OnTerminalSplitterCaptureLost(object? sender, PointerCaptureLostEventArgs eventArgs) =>
        FinishTerminalSplitterDrag();

    private void FinishTerminalSplitterDrag()
    {
        if (!_terminalSplitterDragging)
        {
            return;
        }

        _terminalSplitterDragging = false;
        if (_viewModel.IsTerminalPanelOpen)
        {
            // Persist the drag's intent, not the width clamped by the sidebar, so
            // the panel restores once the sidebar frees the space again.
            _viewModel.SetTerminalPanelSize(_terminalDragIntent ?? Math.Clamp(
                ReadPanelExtent(),
                _viewModel.TerminalPanelMinExtent,
                MainWindowViewModel.TerminalPanelMaxSize));
        }

        _terminalDragIntent = null;
        AnimateTerminalPanel(_viewModel.IsTerminalPanelOpen);
    }
}
