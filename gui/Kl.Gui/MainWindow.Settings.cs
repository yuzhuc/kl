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
    private string _settingsQuery = string.Empty;
    private Views.SettingsOverlayView? _settingsOverlay;
    private SettingsGeneralView? _generalSettingsView;
    private SettingsModelsView? _modelsSettingsView;
    private SettingsIntegrationView? _integrationSettingsView;
    private SettingsCodingView? _codingSettingsView;
    private Border SettingsPanelBorder = null!;
    private Border SettingsNavPanelBorder = null!;
    private Border SettingsNavResizeHandle = null!;
    private ScrollViewer SettingsScroller = null!;
    private ScrollViewer SettingsNavScroller = null!;
    private StackPanel SettingsNavPanel = null!;
    private StackPanel SettingsColumn = null!;
    private Grid SettingsPanesPanel = null!;
    private ContentControl GeneralSettingsHost = null!;
    private ContentControl ModelsSettingsHost = null!;
    private ContentControl IntegrationSettingsHost = null!;
    private ContentControl CodingSettingsHost = null!;
    private TextBox SettingsSearchBox = null!;
    private TextBlock SettingsNoMatch = null!;

    /// <summary>Inflated settings root for tests: window.FindControl cannot see lazily parsed names.</summary>
    internal Views.SettingsOverlayView SettingsOverlay
    {
        get
        {
            EnsureSettingsOverlay();
            return _settingsOverlay!;
        }
    }

    /// <summary>Inflates the settings page on first open instead of at startup.</summary>
    private void EnsureSettingsOverlay()
    {
        if (_settingsOverlay is not null)
        {
            return;
        }
        _settingsOverlay = new Views.SettingsOverlayView();
        SettingsOverlayHost.Content = _settingsOverlay;
        SettingsPanelBorder = _settingsOverlay.FindControl<Border>("SettingsPanelBorder")!;
        SettingsNavPanelBorder = _settingsOverlay.FindControl<Border>("SettingsNavPanelBorder")!;
        SettingsNavResizeHandle = _settingsOverlay.FindControl<Border>("SettingsNavResizeHandle")!;
        SettingsScroller = _settingsOverlay.FindControl<ScrollViewer>("SettingsScroller")!;
        SettingsNavScroller = _settingsOverlay.FindControl<ScrollViewer>("SettingsNavScroller")!;
        SettingsNavPanel = _settingsOverlay.FindControl<StackPanel>("SettingsNavPanel")!;
        SettingsColumn = _settingsOverlay.FindControl<StackPanel>("SettingsColumn")!;
        SettingsPanesPanel = _settingsOverlay.FindControl<Grid>("SettingsPanesPanel")!;
        GeneralSettingsHost = _settingsOverlay.FindControl<ContentControl>("GeneralSettingsHost")!;
        ModelsSettingsHost = _settingsOverlay.FindControl<ContentControl>("ModelsSettingsHost")!;
        IntegrationSettingsHost = _settingsOverlay.FindControl<ContentControl>("IntegrationSettingsHost")!;
        CodingSettingsHost = _settingsOverlay.FindControl<ContentControl>("CodingSettingsHost")!;
        SettingsSearchBox = _settingsOverlay.FindControl<TextBox>("SettingsSearchBox")!;
        SettingsNoMatch = _settingsOverlay.FindControl<TextBlock>("SettingsNoMatch")!;
        SettingsPanesPanel.LayoutUpdated += (_, _) => FlushDeferredAccessibility();
        SettingsNavScroller.SizeChanged += (_, _) => FitSettingsNavWidth();
        SettingsScroller.SizeChanged += (_, _) => SettingsColumn.Width = Math.Min(
            760,
            Math.Max(320, SettingsScroller.Bounds.Width - SettingsScroller.Padding.Left
                - SettingsScroller.Padding.Right));
    }

    private void OnNavSettingsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        CloseMoreMenu();
        // Re-clicking the settings icon while settings is open would reload the
        // draft fields from saved state and drop in-progress edits.
        if (_viewModel.IsSettingsOpen)
        {
            return;
        }

        CaptureFocusReturn(ref _settingsFocusReturn);
        _viewModel.OpenSettings();
    }

    private void OnWorkspacePickerClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control anchor)
        {
            ShowWorkspacePicker(anchor);
        }
    }

    private void OnHomeWorkspaceClicked(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (sender is Control anchor)
        {
            ShowWorkspacePicker(anchor);
        }
    }

    private void ShowWorkspacePicker(Control anchor)
    {
        var flyout = new MenuFlyout();
        foreach (var workspace in _viewModel.Workspaces)
        {
            var item = new MenuItem { Header = workspace.Name };
            item.Click += async (_, _) =>
            {
                await _viewModel.SelectWorkspaceAsync(workspace);
                FocusComposer();
            };
            flyout.Items.Add(item);
        }
        flyout.Items.Add(new Separator());
        var add = new MenuItem { Header = Loc.T("添加工作区…") };
        add.Click += async (_, _) => await PickWorkspaceAsync();
        flyout.Items.Add(add);
        flyout.ShowAt(anchor);
    }

    internal void OnMemoryScopeWorkspaceClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SetMemoryScope("workspace");

    internal void OnMemoryScopeUserClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SetMemoryScope("user");

    internal void OnRefreshMemoryClicked(object? sender, RoutedEventArgs eventArgs) =>
        _ = _viewModel.RefreshMemoryAsync();

    internal void OnNewMemoryClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.StartNewMemory();

    internal async void OnSaveMemoryClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveMemoryAsync();

    internal async void OnDeleteMemoryClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.DeleteMemoryAsync();

    internal async void OnMemoryEntryClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string name })
        {
            await _viewModel.LoadMemoryAsync(name);
        }
    }

    internal void OnRefreshConfigClicked(object? sender, RoutedEventArgs eventArgs) =>
        _ = _viewModel.RefreshConfigAsync();

    internal void OnRefreshHooksClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.RefreshHooks();

    internal async void OnRefreshGitClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.RefreshGitAsync();

    internal async void OnRefreshWorktreesClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.RefreshWorktreesAsync();

    internal async void OnRunReviewClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.RunReviewAsync();

    internal async void OnCreateWorktreeClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.CreateWorktreeAsync();

    internal void OnDeleteWorktreeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: WorktreeRow row })
        {
            _viewModel.RequestDeleteWorktree(row);
        }
    }

    internal void OnCancelWorktreeDeleteClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CancelDeleteWorktree();

    internal async void OnConfirmWorktreeDeleteClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.ConfirmDeleteWorktreeAsync();

    internal void OnOpenWorktreeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: WorktreeRow row } && Directory.Exists(row.Path))
        {
            OpenInFileTarget(row.Path);
        }
    }

    internal void OnOpenHooksClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (BlockRemoteLocalPath(Loc.T("打开 hooks.toml")))
        {
            return;
        }
        var path = _viewModel.HooksFilePath;
        if (File.Exists(path))
        {
            OpenInFileTarget(path);
            return;
        }

        Directory.CreateDirectory(_viewModel.KlHomeDirectory);
        Process.Start(new ProcessStartInfo
        {
            FileName = _viewModel.KlHomeDirectory,
            UseShellExecute = true
        });
    }

    internal void OnOpenMemorySettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        SwitchSettingsPane(SettingsPane.Memory);

    internal void OnOpenWorktreesSettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        SwitchSettingsPane(SettingsPane.Worktrees);

    internal void OnOpenModelsSettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        SwitchSettingsPane(SettingsPane.Models);

    internal void OnAddProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenProviderForm();

    internal void OnCancelProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseProviderForm();

    internal async void OnSaveProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveProviderAsync();

    internal void OnEditProviderClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ProviderCardRow provider })
        {
            _viewModel.OpenProviderDetail(provider);
        }
    }

    internal void OnCloseProviderDetailClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseProviderDetail();

    internal void OnSaveProviderProfileClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SaveProviderProfile();

    internal async void OnSaveProviderConnectionClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveProviderConnectionAsync();

    internal void OnDeleteProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenProviderDeleteConfirm();

    internal void OnCancelDeleteProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CancelProviderDeleteConfirm();

    internal async void OnConfirmDeleteProviderClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.ConfirmDeleteProviderAsync();

    internal void OnAddProviderModelClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenAddProviderModel();

    internal async void OnFetchProviderModelsClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.FetchProviderModelsAsync();

    internal void OnEditProviderModelClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ProviderModelRow model })
        {
            _viewModel.OpenEditProviderModel(model);
        }
    }

    internal async void OnDeleteProviderModelClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ProviderModelRow model })
        {
            await _viewModel.DeleteProviderModelAsync(model);
        }
    }

    internal void OnCancelProviderModelClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseProviderModelForm();

    internal async void OnSaveProviderModelClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveProviderModelAsync();

    internal async void OnSaveProviderApiKeyClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveProviderDetailApiKeyAsync();

    internal async void OnProviderEnabledChanged(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is ToggleSwitch { DataContext: ProviderCardRow provider } toggle)
        {
            await _viewModel.SetProviderEnabledAsync(provider, toggle.IsChecked == true);
        }
    }

    internal async void OnProviderModelEnabledChanged(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is ToggleSwitch { DataContext: ProviderModelRow model } toggle)
        {
            await _viewModel.SetProviderModelEnabledAsync(model, toggle.IsChecked == true);
        }
    }

    internal void OnOpenProviderWebsiteClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string url }
            && Uri.TryCreate(url, UriKind.Absolute, out var uri)
            && (uri.Scheme == Uri.UriSchemeHttp || uri.Scheme == Uri.UriSchemeHttps))
        {
            try
            {
                Process.Start(new ProcessStartInfo { FileName = uri.AbsoluteUri, UseShellExecute = true });
            }
            catch (Exception error)
            {
                _viewModel.ReportError(Loc.F("无法打开官网链接：{0}", (error.Message)));
            }
        }
    }

    internal void OnFollowUpModeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string mode })
        {
            _viewModel.SetFollowUpMode(mode);
        }
    }

    internal void OnMotionModeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string mode })
        {
            _viewModel.SetReduceMotionMode(mode);
        }
    }

    internal void OnDiffMarkerModeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string mode })
        {
            _viewModel.SetDiffMarkerMode(mode);
        }
    }


    internal void OnRefreshCredentialsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.RefreshCredentials();

    internal void OnOpenCredentialsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var directory = _viewModel.CredentialsDirectory;
        Directory.CreateDirectory(directory);
        Process.Start(new ProcessStartInfo
        {
            FileName = directory,
            UseShellExecute = true
        });
    }

    internal async void OnDeleteAllMemoriesClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.DeleteAllMemoriesAsync();

    internal async void OnScanImportsClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.DiscoverImportsAsync();

    internal async void OnImportSelectedClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.ImportSelectedAsync();

    internal void OnOpenImportSourceClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (BlockRemoteLocalPath(Loc.T("打开导入源目录")))
        {
            return;
        }
        var path = Directory.Exists(_viewModel.ImportCodexHome)
            ? _viewModel.ImportCodexHome
            : _viewModel.ImportClaudeHome;
        if (!Directory.Exists(path))
        {
            _viewModel.ReportError(Loc.T("没有找到 Codex 或 Claude 配置目录。"));
            return;
        }

        OpenDirectory(path, Loc.T("导入来源"));
    }

    internal void OnRefreshMcpToolsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _ = _viewModel.RefreshMcpToolsAsync();

    internal void OnShortcutEditClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ShortcutRowViewModel row })
        {
            _viewModel.BeginShortcutCapture(row);
            SettingsScroller.Offset = new Vector(0, 0);
        }
    }

    internal void OnShortcutResetClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ShortcutRowViewModel row })
        {
            _viewModel.ResetShortcut(row);
        }
    }

    internal void OnCancelShortcutCaptureClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CancelShortcutCapture();

    internal void OnSettingsNavClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string name }
            && Enum.TryParse<SettingsPane>(name, out var pane))
        {
            SwitchSettingsPane(pane);
        }
    }

    private void SwitchSettingsPane(SettingsPane pane)
    {
        EnsureSettingsOverlay();
        // Clicking the already-selected item is a no-op: re-running the switch
        // would reset the pane scroll under the user.
        if (pane == _viewModel.ActiveSettingsPane)
        {
            return;
        }

        _viewModel.SelectSettingsPane(pane);
        ApplySettingsSearch();
        SettingsScroller.Offset = new Vector(0, 0);
        _accessibleNamesPending = true;
        _settingsTitleFocusPending = true;
    }

    /// <summary>Clicking blank space drops the text focus, as Codex does.</summary>
    internal void OnOpenRemoteCoreSettingsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        SwitchSettingsPane(SettingsPane.Connections);
        var tab = SettingsPanesPanel.GetLogicalDescendants().OfType<Button>()
            .FirstOrDefault(button => button.Tag is "connect:other");
        if (tab is not null && !tab.Classes.Contains("active"))
        {
            OnSettingsTabClicked(tab, new RoutedEventArgs());
        }

        _codingSettingsView?.FindControl<TextBox>("RemoteEndpointBox")?.Focus();
    }

    internal void OnSettingsScrollerPointerPressed(object? sender, PointerPressedEventArgs eventArgs) =>
        FocusManager?.Focus(null, NavigationMethod.Unspecified, KeyModifiers.None);

    /// <summary>Codex keeps the appearance pane's advanced card collapsed until asked for.</summary>
    internal void OnAppearanceAdvancedClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_generalSettingsView?.FindControl<StackPanel>("AppearanceAdvancedPanel") is not { } panel
            || _generalSettingsView?.FindControl<Avalonia.Controls.Shapes.Path>("AppearanceAdvancedChevronRight") is not { } right
            || _generalSettingsView?.FindControl<Avalonia.Controls.Shapes.Path>("AppearanceAdvancedChevronDown") is not { } down)
        {
            return;
        }

        panel.IsVisible = !panel.IsVisible;
        right.IsVisible = !panel.IsVisible;
        down.IsVisible = panel.IsVisible;
    }

    /// <summary>Marks the selected appearance preview and routes clicks to the theme mode.</summary>
    private bool _settingsViewsReady;

    /// <summary>Builds the heavy settings views on first open instead of at startup.</summary>
    private void EnsureSettingsViews()
    {
        if (_settingsViewsReady)
        {
            return;
        }
        _settingsViewsReady = true;
        EnsureSettingsOverlay();
        _generalSettingsView = new SettingsGeneralView();
        _modelsSettingsView = new SettingsModelsView();
        _integrationSettingsView = new SettingsIntegrationView();
        _codingSettingsView = new SettingsCodingView();
        GeneralSettingsHost.Content = _generalSettingsView;
        ModelsSettingsHost.Content = _modelsSettingsView;
        IntegrationSettingsHost.Content = _integrationSettingsView;
        CodingSettingsHost.Content = _codingSettingsView;
        WireSettingsChevrons();
        WireComboBoxMenus(_settingsOverlay);
        ApplyMotionMode();
    }

    private void WireSettingsChevrons()
    {
        var modeCards = SettingsPanesPanel.GetLogicalDescendants().OfType<Border>()
            .Where(card => card.Classes.Contains("settings-mode-card"))
            .ToList();
        foreach (var card in modeCards)
        {
            if (card.Tag is not string mode)
            {
                continue;
            }

            card.Cursor = new Cursor(StandardCursorType.Hand);
            card.PointerPressed += (_, _) => _viewModel.SetThemeMode(mode);
        }

        UpdateThemeModeCards();
    }

    private void UpdateThemeModeCards()
    {
        foreach (var card in SettingsPanesPanel.GetLogicalDescendants().OfType<Border>()
                     .Where(card => card.Classes.Contains("settings-mode-card")))
        {
            var active = card.Tag is string mode && mode == _viewModel.ThemeMode;
            card.BorderBrush = new SolidColorBrush(Color.Parse(active ? "#606ACC" : "#2E2E31"));
            card.BorderThickness = new Thickness(active ? 2 : 1);
        }
    }

    internal void OnSettingsTabClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Button { Tag: string tag } current)
        {
            return;
        }

        // Re-clicking the selected tab would replay the page fade; keep it still.
        if (current.Classes.Contains("active"))
        {
            return;
        }

        var group = tag.Split(':')[0];
        if (current.Parent is Panel panel)
        {
            foreach (var sibling in panel.Children.OfType<Button>())
            {
                if (sibling.Tag is string siblingTag && siblingTag.StartsWith(group + ":", StringComparison.Ordinal))
                {
                    sibling.Classes.Set("active", sibling == current);
                }
            }
        }

        foreach (var page in SettingsPanesPanel.GetLogicalDescendants().OfType<Control>())
        {
            if (!page.Classes.Contains("settings-tab-page") || page.Tag is not string pageTag)
            {
                continue;
            }

            if (!pageTag.StartsWith(group + ":", StringComparison.Ordinal))
            {
                continue;
            }

            page.IsVisible = pageTag == tag;
        }
    }

    internal void OnEditAgentsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        EnsureMainOverlays();
        _viewModel.OpenAgentsEditor();
    }

    internal void OnCloseAgentsEditorClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseAgentsEditor();

    internal void OnSaveAgentsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SaveAgents();

    /// <summary>Chevron rows without a destination become clickable and open the detail sheet.</summary>
    private bool _lazyPagesReady;
    /// <summary>Inflates the non-chat pages on first navigation instead of at startup.</summary>
    private void EnsureLazyPages()
    {
        if (_lazyPagesReady)
        {
            return;
        }
        _lazyPagesReady = true;
        AutomationMainHost.Content = new Views.AutomationMainView();
    }

    private void OnLazyPagesChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(MainWindowViewModel.IsPluginsPage)
            || e.PropertyName == nameof(MainWindowViewModel.IsAutomationPage)
            || e.PropertyName == nameof(MainWindowViewModel.IsLibraryPage))
        {
            EnsureLazyPages();
        }
    }

    private void OnSettingsPaneChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is null || !e.PropertyName.StartsWith("IsSettings", StringComparison.Ordinal))
            return;
        if (_viewModel.IsSettingsOpen)
        {
            EnsureSettingsOverlay();
            EnsureSettingsViews();
            // A pane switch needs a layout pass before names and title focus can be set.
            _accessibleNamesPending = true;
            _settingsTitleFocusPending = true;
        }
        if (e.PropertyName is nameof(MainWindowViewModel.IsSettingsProviders)
            or nameof(MainWindowViewModel.IsSettingsOpen))
        {
            UpdateProviderAutoRefresh();
        }
        Dispatcher.UIThread.Post(ScrollActiveSettingsNavIntoView, DispatcherPriority.Loaded);
    }

    private void UpdateProviderAutoRefresh()
    {
        if (_viewModel.IsSettingsOpen && _viewModel.IsSettingsProviders)
        {
            if (!_providerRefreshTimer.IsEnabled)
            {
                _providerRefreshTimer.Start();
            }
            return;
        }

        _providerRefreshTimer.Stop();
    }

    private void OnProviderRefreshTimerTick(object? sender, EventArgs eventArgs)
    {
        if (!_viewModel.IsSettingsOpen
            || !_viewModel.IsSettingsProviders
            || _viewModel.IsProviderDetailOpen
            || _viewModel.IsProviderFormOpen)
        {
            if (!_viewModel.IsSettingsOpen || !_viewModel.IsSettingsProviders)
            {
                _providerRefreshTimer.Stop();
            }
            return;
        }

        _ = _viewModel.RefreshProvidersAsync(force: true, announce: false);
    }

    // Keep the selected row visible, as Codex does when a pane deep in the list is opened.
    private void ScrollActiveSettingsNavIntoView()
    {
        if (_settingsOverlay is null)
        {
            return;
        }
        foreach (var child in SettingsNavPanel.Children)
        {
            if (child is Button { Classes: var classes } button && classes.Contains("active"))
            {
                button.BringIntoView();
                break;
            }
        }
    }

    // The ScrollViewer measures its content at content width, so stretch the nav rows ourselves.
    private void FitSettingsNavWidth()
    {
        if (SettingsNavScroller.Bounds.Width > 0)
            SettingsNavPanel.Width = SettingsNavScroller.Bounds.Width - 16;
    }

    /// <summary>Codex hangs a menu off the right edge of its trigger instead of centring it.</summary>
    private void WireComboBoxMenus(Control? root = null)
    {
        foreach (var combo in (root ?? this).GetLogicalDescendants().OfType<ComboBox>())
        {
            combo.DropDownOpened += (_, _) =>
            {
                if (combo.GetVisualDescendants().OfType<Popup>().FirstOrDefault() is { } popup)
                {
                    popup.Placement = PlacementMode.BottomEdgeAlignedRight;
                }
            };
        }
    }

    internal void OnSettingsSearchChanged(object? sender, TextChangedEventArgs eventArgs) =>
        ApplySettingsSearch();

    /// <summary>
    /// Settings panes are static XAML, so the search matches each card's own text
    /// instead of duplicating a keyword list in the view model. A query that only
    /// hits another pane jumps to the first pane that has a match.
    /// </summary>
    private void ApplySettingsSearch()
    {
        if (_settingsOverlay is null)
        {
            // The settings page parses on first open; there is nothing to search before that.
            return;
        }
        var query = SettingsSearchBox.Text?.Trim() ?? string.Empty;
        if (query == _settingsQuery)
        {
            // SwitchSettingsPane re-enters with the same query; only the new pane's
            // highlights need updating.
            ApplySettingsHighlights(query, visibleOnly: true);
            return;
        }

        var previous = _settingsQuery;
        _settingsQuery = query;
        // A card that did not match a shorter query cannot match a longer one that
        // starts with it, so hidden cards can be skipped while typing forward.
        var prefix = previous.Length > 0
            && query.Length > previous.Length
            && query.StartsWith(previous, StringComparison.OrdinalIgnoreCase);

        var currentHasMatch = false;
        StackPanel? firstMatch = null;
        foreach (var pane in SettingsPanesPanel.GetLogicalDescendants().OfType<StackPanel>()
                     .Where(pane => pane.Classes.Contains("settings-pane")))
        {
            var paneHasMatch = false;
            foreach (var card in pane.Children.OfType<Control>())
            {
                var isTabPage = card.Classes.Contains("settings-tab-page");
                if (!isTabPage && prefix && !card.IsVisible)
                {
                    continue;
                }

                var match = query.Length == 0
                    || card.GetLogicalDescendants().OfType<TextBlock>().Any(
                        block => block.Text?.Contains(query, StringComparison.OrdinalIgnoreCase) == true);
                paneHasMatch |= match;
                // Tab pages own their visibility; the search must not reveal every tab at once.
                if (!isTabPage)
                {
                    card.IsVisible = match;
                }
            }

            if (paneHasMatch)
            {
                firstMatch ??= pane;
                currentHasMatch |= pane.IsVisible;
            }
        }

        if (query.Length > 0 && !currentHasMatch && firstMatch?.Tag is string tag
            && Enum.TryParse<SettingsPane>(tag, out var target))
        {
            SwitchSettingsPane(target);
        }

        ApplySettingsHighlights(query, prefix);
        SettingsNoMatch.IsVisible = query.Length > 0 && firstMatch is null;
    }

    private void ApplySettingsHighlights(string query, bool visibleOnly)
    {
        foreach (var label in SettingsPanesPanel.GetLogicalDescendants().OfType<Controls.HighlightTextBlock>())
        {
            if (visibleOnly && query.Length > 0 && !label.IsEffectivelyVisible)
            {
                continue;
            }

            label.HighlightQuery = query.Length == 0 ? null : query;
        }
    }

    internal void OnAddWorkspaceClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.OpenCreateProjectDialog();
        Dispatcher.UIThread.Post(() => ProjectNameBox.Focus(), DispatcherPriority.Background);
    }

    internal async void OnCreateProjectBrowseClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = Loc.T("选择源文件夹"),
            AllowMultiple = false
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrWhiteSpace(path))
        {
            _viewModel.SetProjectSourcePath(path);
        }
    }

    internal void OnCreateProjectCancelClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseCreateProjectDialog();

    internal void OnCreateProjectConfirmClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CreateProjectFromDraft();

    private async Task PickWorkspaceAsync()
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = Loc.T("选择工作区"),
            AllowMultiple = false
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrWhiteSpace(path))
        {
            _viewModel.AddWorkspace(path);
        }
    }

    internal async void OnTestConnectionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        await _viewModel.TestConnectionAsync();
    }

    private void OnSaveLibraryItemClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (string.IsNullOrWhiteSpace(_viewModel.LibraryDraftContent))
        {
            return;
        }

        _viewModel.SaveLibraryItem();
        ShowToast(Loc.T("已保存"));
    }


    private void OnInsertLibraryItemClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: LibraryItemViewModel item })
        {
            _viewModel.InsertLibraryItem(item);
            ShowToast(Loc.T("已插入输入框"));
        }
    }

    private void OnDeleteLibraryItemClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: LibraryItemViewModel item })
        {
            _viewModel.DeleteLibraryItem(item);
            ShowToast(Loc.T("已删除"));
        }
    }

    private void OnPermissionAutoClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HideOwnerFlyout(sender);
        _viewModel.SetPermissionMode("auto");
    }

    private void OnPermissionFullClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HideOwnerFlyout(sender);
        _viewModel.SetPermissionMode("full");
    }

    private void OnPermissionAskClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HideOwnerFlyout(sender);
        _viewModel.SetPermissionMode("ask");
    }

    private bool _suppressPermissionFlyoutToggle;

    private void OnPermissionChipPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (sender is Button button
            && eventArgs.GetCurrentPoint(button).Properties.IsLeftButtonPressed
            && button.Flyout is { IsOpen: false } flyout)
        {
            flyout.ShowAt(button);
            _suppressPermissionFlyoutToggle = true;
        }
    }

    private void OnPermissionChipClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_suppressPermissionFlyoutToggle)
        {
            _suppressPermissionFlyoutToggle = false;
            eventArgs.Handled = true;
        }
    }
    private void OnPermissionFlyoutOpened(object? sender, EventArgs eventArgs)
    {
        PermissionFlyoutCard.Opacity = 0;
        Dispatcher.UIThread.Post(() => PermissionFlyoutCard.Opacity = 1, DispatcherPriority.Render);
    }
    private void OnDismissFullAccessWarningClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.DismissFullAccessWarning(forever: false);

    private void OnHideFullAccessWarningClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.DismissFullAccessWarning(forever: true);

    private void OnPermissionLearnMoreClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HideOwnerFlyout(sender);
        _viewModel.OpenSettings(SettingsPane.General);
    }

    /// <summary>Closes the Flyout that hosts a clicked row.</summary>
    private static void HideOwnerFlyout(object? sender)
    {
        if (sender is Control control)
        {
            control.FindAncestorOfType<Button>()?.Flyout?.Hide();
        }
    }


    internal async void OnSaveModelClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveModelAsync();

    internal async void OnSaveApiKeyClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveApiKeyAsync();

    internal async void OnSaveCustomInstructionsClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.SaveCustomInstructionsAsync();

    private async void OnExportConversationClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var markdown = _viewModel.BuildSessionMarkdown();
        if (markdown.Length == 0)
        {
            return;
        }

        var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
        {
            Title = Loc.T("导出会话"),
            SuggestedFileName = _viewModel.SessionExportFileName,
            DefaultExtension = "md",
            FileTypeChoices =
            [
                new FilePickerFileType("Markdown") { Patterns = ["*.md"] }
            ]
        });
        if (file is null)
        {
            return;
        }

        try
        {
            await using var stream = await file.OpenWriteAsync();
            await using var writer = new StreamWriter(stream, System.Text.Encoding.UTF8);
            await writer.WriteAsync(markdown);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _viewModel.ReportError(Loc.F("导出会话失败：{0}", (error.Message)));
        }
    }

    private async void OnForkSessionClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.ForkActiveSessionAsync();

    private async void OnCompactSessionClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.CompactActiveSessionAsync();

    internal async void OnRunDoctorClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.RunDoctorAsync();

    private async void OnRetryCoreClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.IsCoreReadOnly)
        {
            await _viewModel.TakeOverWriteAsync();
            return;
        }

        await _viewModel.RetryCoreAsync();
    }

    private async void OnApprovalAllowClicked(object? sender, RoutedEventArgs eventArgs) =>
        await RespondApprovalAsync(sender, "allow");

    private async void OnApprovalAllowSessionClicked(object? sender, RoutedEventArgs eventArgs) =>
        await RespondApprovalAsync(sender, "allow_session");

    private async void OnApprovalDenyClicked(object? sender, RoutedEventArgs eventArgs) =>
        await RespondApprovalAsync(sender, "deny");

    // Approvals are inline per tool item, so the button's DataContext names the call.
    private async Task RespondApprovalAsync(object? sender, string decision)
    {
        if (sender is Control { DataContext: ChatItemViewModel item })
        {
            await _viewModel.RespondApprovalAsync(item, decision);
        }
    }

    internal void OnResetSettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ResetSettingsDefaults();

    internal void OnRefreshStorageClicked(object? sender, RoutedEventArgs eventArgs) =>
        _ = _viewModel.RefreshStorageAsync();

    internal void OnRefreshAuditClicked(object? sender, RoutedEventArgs eventArgs) =>
        _ = _viewModel.RefreshAuditAsync();

    private void OnSkillRowClicked(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: SkillRow row })
        {
            _ = _viewModel.OpenSkillAsync(row.Name);
        }
    }

    internal void OnPluginGearClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenPluginSettings();

    internal void OnAddPluginClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal async void OnAddPluginMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var action = (sender as MenuItem)?.Tag as string;
        switch (action)
        {
            case "upload":
            {
                var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
                {
                    Title = Loc.T("选择插件压缩包"),
                    AllowMultiple = false,
                });
                var path = files.FirstOrDefault()?.TryGetLocalPath();
                if (!string.IsNullOrWhiteSpace(path))
                {
                    await _viewModel.InstallPluginAsync(path);
                    ShowToast(_viewModel.PluginStatus);
                }

                break;
            }
            case "create":
                OnOpenPluginDirectoryClicked(sender, eventArgs);
                ShowToast(Loc.T("在插件目录中创建插件后点击刷新。"));
                break;
            case "mcp":
                _viewModel.OpenSettings(SettingsPane.Plugins);
                ShowToast(Loc.T("MCP 服务器请在设置中配置。"));
                break;
            default:
                ShowToast(Loc.T("暂不支持添加插件市场。"));
                break;
        }
    }

    internal void OnPublicPluginsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ShowPublicPlugins();

    internal void OnPersonalPluginsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ShowPersonalPlugins();

    internal void OnMarketSectionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: MarketSection section })
        {
            section.Toggle();
        }
    }

    internal void OnToggleSystemSkillsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ToggleSystemSkills();

    private static bool CameFromButton(object? source)
    {
        var current = source as Control;
        while (current is not null)
        {
            if (current is Button)
            {
                return true;
            }

            if (current.Classes.Contains("market-row"))
            {
                return false;
            }

            current = current.Parent as Control;
        }

        return false;
    }

    private async void OnMarketRowClicked(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (CameFromButton(eventArgs.Source))
        {
            return;
        }

        if (sender is Control { DataContext: MarketPluginRow row })
        {
            if (row.InstalledPlugin is { } installed)
            {
                _viewModel.OpenPluginDetail(installed);
                return;
            }

            await _viewModel.InstallMarketPluginAsync(row);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    private void OnPersonalRowClicked(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (CameFromButton(eventArgs.Source))
        {
            return;
        }

        if (sender is Control { DataContext: PluginItemViewModel plugin })
        {
            _viewModel.OpenPluginDetail(plugin);
        }
    }

    private async void OnMarketPluginAddClicked(object? sender, RoutedEventArgs eventArgs)
    {
        eventArgs.Handled = true;
        if (sender is Button { DataContext: MarketPluginRow row })
        {
            await _viewModel.InstallMarketPluginAsync(row);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    internal void OnMarketPluginMenuClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    private PluginItemViewModel? GetMenuPlugin(object? sender) =>
        (sender as Control)?.DataContext switch
        {
            MarketPluginRow row => row.InstalledPlugin,
            PluginItemViewModel plugin => plugin,
            _ => _viewModel.SelectedPlugin,
        };

    internal void OnPluginMenuDetailsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (GetMenuPlugin(sender) is { } plugin)
        {
            _viewModel.OpenPluginDetail(plugin);
        }
    }

    internal async void OnPluginMenuToggleClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (GetMenuPlugin(sender) is { } plugin)
        {
            await _viewModel.SetPluginEnabledAsync(plugin, !plugin.Enabled);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    internal async void OnPluginMenuReloadClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (GetMenuPlugin(sender) is { } plugin)
        {
            await _viewModel.ReloadPluginAsync(plugin);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    internal void OnPluginDetailBackClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ClosePluginDetail();

    internal void OnPluginDetailMoreClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal async void OnPluginDetailToggleClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.SelectedPlugin is { } plugin)
        {
            await _viewModel.SetPluginEnabledAsync(plugin, !plugin.Enabled);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    internal async void OnPluginDetailReloadClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.SelectedPlugin is { } plugin)
        {
            await _viewModel.ReloadPluginAsync(plugin);
            ShowToast(_viewModel.PluginStatus);
        }
    }

    internal void OnPluginSettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        ShowToast(Loc.T("该插件没有可配置项。"));

    internal void OnTryPluginClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.TryPlugin();

    internal void OnSkillTryClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.TryPlugin(_viewModel.SelectedSkillName);

    private void OnPluginHeroSkillClicked(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: SkillRow row })
        {
            _viewModel.TryPlugin(row.Name);
        }
    }

    internal void OnPluginWebsiteClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.SelectedPlugin?.Website is not { Length: > 0 } url)
        {
            return;
        }

        try
        {
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(url)
            {
                UseShellExecute = true,
            });
        }
        catch (Exception error) when (error is System.ComponentModel.Win32Exception
            or InvalidOperationException
            or System.IO.IOException)
        {
            ShowToast(Loc.T("无法打开网站。"), isError: true);
        }
    }

    private void OnCloseSkillDetailClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseSkillDetail();

    internal void OnOpenStateDirectoryClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenDirectory(_viewModel.StateDirectory, Loc.T("数据目录"));

    internal void OnOpenKlHomeClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (BlockRemoteLocalPath(Loc.T("打开 KL Home")))
        {
            return;
        }
        OpenDirectory(_viewModel.KlHomeDirectory, "KL Home");
    }

    internal void OnOpenCoreConfigClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (BlockRemoteLocalPath(Loc.T("打开 config.toml")))
        {
            return;
        }
        var path = _viewModel.ConfigFilePath;
        if (File.Exists(path))
        {
            OpenInFileTarget(path);
            return;
        }
        OpenDirectory(_viewModel.KlHomeDirectory, "KL Home");
    }

    private void OpenInFileTarget(string path)
    {
        if (_viewModel.FileOpenTargetIndex == 1 && TryOpenInVsCode(path))
        {
            return;
        }

        Process.Start(new ProcessStartInfo { FileName = path, UseShellExecute = true });
    }

    private static bool TryOpenInVsCode(string path)
    {
        try
        {
            var start = new ProcessStartInfo("code") { UseShellExecute = true };
            start.ArgumentList.Add("--reuse-window");
            start.ArgumentList.Add(path);
            using var process = Process.Start(start);
            return process is not null;
        }
        catch (Exception error) when (error is InvalidOperationException
            or System.ComponentModel.Win32Exception
            or PlatformNotSupportedException)
        {
            return false;
        }
    }

    internal async void OnExportStateBackupClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
        {
            Title = Loc.T("导出设置备份"),
            SuggestedFileName = "kl-gui-state.json",
            DefaultExtension = "json",
            FileTypeChoices = [new FilePickerFileType("JSON") { Patterns = ["*.json"] }]
        });
        var path = file?.TryGetLocalPath();
        if (!string.IsNullOrWhiteSpace(path))
        {
            _viewModel.ExportStateBackup(path);
        }
    }

    internal async void OnImportStateBackupClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = Loc.T("导入设置备份"),
            AllowMultiple = false,
            FileTypeFilter = [new FilePickerFileType("JSON") { Patterns = ["*.json"] }]
        });
        var path = files.Count > 0 ? files[0].TryGetLocalPath() : null;
        if (!string.IsNullOrWhiteSpace(path))
        {
            _viewModel.ImportStateBackup(path);
        }
    }

    internal void OnOpenPluginDirectoryClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (BlockRemoteLocalPath(Loc.T("打开插件目录")))
        {
            return;
        }
        OpenDirectory(_viewModel.PluginDirectoryPath, Loc.T("插件目录"));
    }

    private bool BlockRemoteLocalPath(string label)
    {
        if (!_viewModel.IsRemoteCore)
        {
            return false;
        }
        _viewModel.ReportError(MainWindowViewModel.RemoteDisabled(label));
        return true;
    }

    private async void OnRefreshPluginsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.RefreshPlugins();
        await _viewModel.RefreshPluginsAsync();
    }

    internal async void OnReloadPluginClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: PluginItemViewModel plugin })
        {
            await _viewModel.ReloadPluginAsync(plugin);
        }
    }

    internal async void OnPluginToggled(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is ToggleSwitch { DataContext: PluginItemViewModel plugin } toggle)
        {
            await _viewModel.SetPluginEnabledAsync(plugin, toggle.IsChecked == true);
        }
    }

    internal void OnOpenPluginSettingsClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.OpenSettings(SettingsPane.Plugins);




    internal async void OnImportPluginClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = Loc.T("选择包含 plugin.json 的插件目录"),
            AllowMultiple = false
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (string.IsNullOrWhiteSpace(path))
        {
            return;
        }

        if (_viewModel.ImportPlugin(path) && _viewModel.LastImportedPluginPath is { } target)
        {
            await _viewModel.InstallPluginAsync(target);
        }
    }

    private void OpenDirectory(string path, string label)
    {
        try
        {
            Directory.CreateDirectory(path);
            Process.Start(new ProcessStartInfo
            {
                FileName = path,
                UseShellExecute = true
            });
        }
        catch (Exception error)
        {
            _viewModel.ReportError(Loc.F("无法打开{0}：{1}", (label), (error.Message)));
        }
    }

    internal async void OnCopyStatePathClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard is null)
        {
            return;
        }
        try
        {
            await clipboard.SetTextAsync(_viewModel.StateFilePath);
            ShowToast(Loc.T("已复制"));
        }
        catch (Exception error)
        {
            _viewModel.ReportError(Loc.F("无法复制状态文件路径：{0}", (error.Message)));
        }
    }

    private async void OnCopyMessageClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Control { DataContext: ChatItemViewModel item } control)
        {
            return;
        }
        var clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard is null)
        {
            return;
        }
        try
        {
            await clipboard.SetTextAsync(item.Text);
            if (control is not Button button)
            {
                return;
            }
            ToolTip.SetTip(button, Loc.T("已复制"));
            button.Opacity = 1;
            await Task.Delay(1200);
            ToolTip.SetTip(button, Loc.T("复制回复"));
            button.Opacity = 0.72;
        }
        catch (Exception error)
        {
            _viewModel.ReportError(Loc.F("无法复制回复：{0}", (error.Message)));
        }
    }

    private void OnLikeMessageClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ChatItemViewModel item })
        {
            item.SetLiked(!item.IsLiked);
        }
    }

    private void OnToggleDurationClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ChatItemViewModel item })
        {
            item.ToggleDuration();
        }
    }

    private Process? _ttsProcess;
    private ChatItemViewModel? _ttsItem;

    private void OnReadAloudClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Control { DataContext: ChatItemViewModel item })
        {
            return;
        }
        if (ReferenceEquals(_ttsItem, item) && _ttsProcess is { HasExited: false })
        {
            StopReadAloud();
            return;
        }
        StopReadAloud();
        if (!OperatingSystem.IsWindows() || string.IsNullOrWhiteSpace(item.Text))
        {
            return;
        }
        try
        {
            // shortcut: raw markdown is read aloud; strip markup if TTS quality matters.
            var file = Path.Combine(Path.GetTempPath(), "kl-readaloud.txt");
            File.WriteAllText(file, item.Text);
            var script = "Add-Type -AssemblyName System.Speech; "
                + "(New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak("
                + "[IO.File]::ReadAllText('" + file.Replace("'", "''") + "'))";
            var process = new Process
            {
                StartInfo = new ProcessStartInfo
                {
                    FileName = "powershell",
                    Arguments = "-NoProfile -Command \"" + script + "\"",
                    CreateNoWindow = true,
                    UseShellExecute = false
                },
                EnableRaisingEvents = true
            };
            process.Exited += (_, _) =>
            {
                Dispatcher.UIThread.Post(() =>
                {
                    if (ReferenceEquals(_ttsItem, item))
                    {
                        StopReadAloud();
                    }
                });
            };
            if (!process.Start())
            {
                return;
            }
            _ttsProcess = process;
            _ttsItem = item;
            item.SetSpeaking(true);
        }
        catch (Exception)
        {
            StopReadAloud();
        }
    }

    private void StopReadAloud()
    {
        try
        {
            if (_ttsProcess is { HasExited: false } running)
            {
                running.Kill();
            }
        }
        catch (Exception)
        {
        }
        _ttsProcess?.Dispose();
        _ttsProcess = null;
        _ttsItem?.SetSpeaking(false);
        _ttsItem = null;
    }

    private void OnDismissErrorClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.DismissError();

    private static string? ReadRemoteToken(string path)
    {
        try
        {
            return File.Exists(path) ? File.ReadAllText(path).Trim() : null;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    internal void OnSaveRemoteCoreClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SaveRemoteCoreSettings();

    internal void OnClearRemoteCoreClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ClearRemoteCoreSettings();

    internal async void OnTestRemoteCoreClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.TestRemoteCoreConnectionAsync();

    internal async void OnReconnectCoreClicked(object? sender, RoutedEventArgs eventArgs) =>
        await _viewModel.RetryCoreAsync();

    internal void OnOpenCleanupClicked(object? sender, RoutedEventArgs eventArgs)
    {
        EnsureMainOverlays();
        _viewModel.OpenCleanupDialog();
    }

    internal void OnCloseCleanupDialogClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseCleanupDialog();

    internal void OnCleanupDeleteClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: SessionItemViewModel session })
        {
            _viewModel.BeginDelete(session);
        }
    }

    internal void OnCloseDialogClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseDialogs();

    internal async void OnEditProjectAddFolderClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var folders = await StorageProvider.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = Loc.T("选择文件夹"),
            AllowMultiple = false
        });
        var path = folders.FirstOrDefault()?.TryGetLocalPath();
        if (!string.IsNullOrWhiteSpace(path))
        {
            _viewModel.SetWorkspaceSourcePath(path);
        }
    }

    internal void OnRemoveWorkspaceFromDialogClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.RemoveWorkspaceFromDialog();

    internal void OnConfirmRenameClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ConfirmRename();

    internal void OnConfirmDeleteClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ConfirmDelete();
}
