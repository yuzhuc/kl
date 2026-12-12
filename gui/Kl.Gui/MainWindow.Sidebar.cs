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
using Kl.Gui.Services;
using Kl.Gui.ViewModels;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private void OnWindowPointerWheelChanged(object? sender, PointerWheelEventArgs eventArgs) =>
        HidePreviewCards();

    private void ConfigureRailPointerNavigation()
    {
        ChatRailButton.AddHandler(
            PointerPressedEvent,
            (_, eventArgs) => ActivateRailSectionFromPointer(eventArgs, AppSection.Chat),
            RoutingStrategies.Tunnel,
            handledEventsToo: true);
        PluginsRailButton.AddHandler(
            PointerPressedEvent,
            (_, eventArgs) => ActivateRailSectionFromPointer(eventArgs, AppSection.Plugins),
            RoutingStrategies.Tunnel,
            handledEventsToo: true);
        AutomationRailButton.AddHandler(
            PointerPressedEvent,
            (_, eventArgs) => ActivateRailSectionFromPointer(eventArgs, AppSection.Automation),
            RoutingStrategies.Tunnel,
            handledEventsToo: true);
    }


    private void OnMoreButtonPointerEntered(object? sender, PointerEventArgs eventArgs)
    {
        _moreMenuHovered = true;
        _moreMenuCloseTimer.Stop();
        if (!_moreMenuPinned && !IsPopupOpen(MorePopup))
        {
            _moreMenuOpenTimer.Start();
        }
    }

    private void OnMoreButtonPointerExited(object? sender, PointerEventArgs eventArgs)
    {
        _moreMenuHovered = false;
        _moreMenuOpenTimer.Stop();
        ScheduleMoreMenuClose();
    }

    internal void OnMoreMenuPointerEntered(object? sender, PointerEventArgs eventArgs)
    {
        _moreMenuHovered = true;
        _moreMenuCloseTimer.Stop();
    }

    internal void OnMoreMenuPointerExited(object? sender, PointerEventArgs eventArgs)
    {
        _moreMenuHovered = false;
        ScheduleMoreMenuClose();
    }

    private void OnMoreMenuOpenTimerTick(object? sender, EventArgs eventArgs)
    {
        _moreMenuOpenTimer.Stop();
        if (!_moreMenuPinned && _moreMenuHovered)
        {
            OpenMoreMenu();
        }
    }

    private void OnMoreMenuCloseTimerTick(object? sender, EventArgs eventArgs)
    {
        _moreMenuCloseTimer.Stop();
        if (!_moreMenuPinned && !_moreMenuHovered)
        {
            ClosePopup(MorePopup);
        }
    }

    private void OnMoreButtonClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _moreMenuOpenTimer.Stop();
        _moreMenuCloseTimer.Stop();
        if (_moreMenuPinned)
        {
            _moreMenuPinned = false;
            ClosePopup(MorePopup);
            return;
        }

        _moreMenuPinned = true;
        OpenMoreMenu();
    }

    internal void OnMorePopupOpened(object? sender, EventArgs eventArgs)
    {
        MoreButton.Classes.Set("open", true);
        Dispatcher.UIThread.Post(() =>
        {
            MoreMenuCard.Opacity = 1;
            SetMoreMenuSlide(0);
        });
    }

    internal void OnMorePopupClosed(object? sender, EventArgs eventArgs)
    {
        MoreButton.Classes.Set("open", false);
        MoreMenuCard.Opacity = 0;
        SetMoreMenuSlide(-3);
        _moreMenuOpenTimer.Stop();
        _moreMenuCloseTimer.Stop();
        _moreMenuPinned = false;
        _moreMenuHovered = MoreButton.IsPointerOver;
    }

    internal void OnToggleAddProjectPinnedClicked(object? sender, RoutedEventArgs eventArgs)
    {
        // Pin buttons sit inside a clickable row: stop the row navigation.
        eventArgs.Handled = true;
        _viewModel.ToggleAddProjectPinned();
    }

    internal void OnToggleCodeReviewPinnedClicked(object? sender, RoutedEventArgs eventArgs)
    {
        eventArgs.Handled = true;
        _viewModel.ToggleCodeReviewPinned();
    }

    internal static void OpenButtonMenu(object? sender)
    {
        if (sender is Button { ContextMenu: { } menu } button)
        {
            menu.Open(button);
        }
    }

    internal void OnPluginsSidebarSearchClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.TogglePluginsSidebarSearch();
        if (_viewModel.IsPluginsSidebarSearchVisible)
        {
            Dispatcher.UIThread.Post(() => PluginsSidebarSearchBox.Focus(), DispatcherPriority.Background);
        }
    }

    internal void OnSidebarPluginClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: PluginItemViewModel plugin })
        {
            _viewModel.OpenPluginDetail(plugin);
        }
    }

    internal void OnAutomationFilterClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal void OnAutomationSidebarSearchClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.ToggleAutomationSidebarSearch();
        if (_viewModel.IsAutomationSidebarSearchVisible)
        {
            Dispatcher.UIThread.Post(() => AutomationSidebarSearchBox.Focus(), DispatcherPriority.Background);
        }
    }

    internal void OnAutomationSidebarItemClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: AutomationItemViewModel automation })
        {
            _viewModel.SelectAutomation(automation);
        }
    }

    internal void OnProjectRowClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: WorkspaceItemViewModel workspace })
        {
            workspace.ToggleProjectsExpanded();
        }
    }

    internal void OnProjectShowAllClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: WorkspaceItemViewModel workspace })
        {
            workspace.ShowAllProjectsSessions = true;
        }
    }

    internal void OnProjectSortClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.ToggleProjectSort();

    internal void OnProjectPinClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (GetWorkspace(sender) is { } workspace)
        {
            _viewModel.ToggleWorkspacePinned(workspace);
        }
    }

    private void OnPinnedRailItemClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not Button { DataContext: PinnedRailItemViewModel item })
        {
            return;
        }

        if (item.IsProject)
        {
            CloseMoreMenu();
            ActivateRailSection(AppSection.Projects);
            return;
        }

        // Already on the code-review draft: don't wipe the composer again.
        if (item.IsActive)
        {
            FocusComposer();
            return;
        }

        CloseMoreMenu();
        _viewModel.StartCodeReviewDraft();
        FocusComposer();
    }

    internal void OnMoreProjectClicked(object? sender, RoutedEventArgs eventArgs)
    {
        CloseMoreMenu();
        ActivateRailSection(AppSection.Projects);
    }

    internal void OnMoreCodeReviewClicked(object? sender, RoutedEventArgs eventArgs)
    {
        CloseMoreMenu();
        if (!_viewModel.IsCodeReviewDraftActive)
        {
            _viewModel.StartCodeReviewDraft();
        }
        FocusComposer();
    }

    private void ScheduleMoreMenuClose()
    {
        if (!_moreMenuPinned)
        {
            _moreMenuCloseTimer.Stop();
            _moreMenuCloseTimer.Start();
        }
    }

    private void OpenMoreMenu()
    {
        if (IsPopupOpen(MorePopup))
        {
            return;
        }

        MoreMenuCard.Opacity = 0;
        SetMoreMenuSlide(-3);
        OpenPopup(MorePopup);
    }

    private void SetMoreMenuSlide(double x)
    {
        if (MoreMenuCard.RenderTransform is TranslateTransform transform)
        {
            transform.X = x;
        }
    }

    private void CloseMoreMenu()
    {
        _moreMenuOpenTimer.Stop();
        _moreMenuCloseTimer.Stop();
        _moreMenuPinned = false;
        _moreMenuHovered = false;
        ClosePopup(MorePopup);
    }

    private void HideMoreMenu()
    {
        CloseMoreMenu();
    }

    private async void OnAttachFilesClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = Loc.T("选择文本或代码附件"),
            AllowMultiple = true
        });
        var paths = files
            .Select(file => file.TryGetLocalPath())
            .Where(path => !string.IsNullOrWhiteSpace(path))
            .Cast<string>();
        _viewModel.AddAttachments(paths);
        FocusComposer();
    }

    private void OnComposerDragOver(object? sender, DragEventArgs eventArgs)
    {
        eventArgs.DragEffects = eventArgs.DataTransfer.Contains(DataFormat.File)
            ? DragDropEffects.Copy
            : DragDropEffects.None;
    }

    private void OnComposerDrop(object? sender, DragEventArgs eventArgs)
    {
        var paths = (eventArgs.DataTransfer.TryGetFiles() ?? [])
            .Select(file => file.TryGetLocalPath())
            .Where(path => !string.IsNullOrWhiteSpace(path))
            .Cast<string>()
            .ToList();
        if (paths.Count == 0)
        {
            return;
        }
        _viewModel.AddAttachments(paths);
        FocusComposer();
        eventArgs.Handled = true;
    }

    private void OnRemoveAttachmentClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: AttachmentItemViewModel attachment })
        {
            _viewModel.RemoveAttachment(attachment);
        }
    }

    private async void OnSendClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (!_viewModel.CanSend)
        {
            return;
        }
        await _viewModel.SendAsync();
        FocusComposer();
        ScrollTranscript();
    }

    private async void OnCancelClicked(object? sender, RoutedEventArgs eventArgs)
    {
        await _viewModel.CancelAsync();
    }

    private async void OnNewSessionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        // Clicking new chat while a turn is streaming used to be ignored, which
        // felt like the old conversation jumping back once it finished. Stop the
        // current turn first so the new chat actually opens.
        if (_viewModel.IsBusy)
        {
            await _viewModel.CancelAsync();
        }

        _viewModel.Navigate(AppSection.Chat);
        await _viewModel.NewSessionAsync();
        FocusComposer();
    }

    internal async void OnSessionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_pinnedDragSkipClick)
        {
            _pinnedDragSkipClick = false;
            return;
        }

        if (sender is Button { DataContext: SessionItemViewModel session })
        {
            // Clicking the already-open session must not reload it: reopening
            // clears the composer draft and resets the message scroll.
            if (session.IsSelected)
            {
                FocusComposer();
                return;
            }

            _viewModel.CloseSettings();
            _viewModel.Navigate(AppSection.Chat);
            await _viewModel.OpenSessionAsync(session);
            FocusComposer();
        }
    }

    internal async void OnWorkspaceClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_pinnedDragSkipClick)
        {
            _pinnedDragSkipClick = false;
            return;
        }

        if (sender is Button { DataContext: WorkspaceItemViewModel workspace })
        {
            _viewModel.Navigate(AppSection.Chat);
            await _viewModel.SelectWorkspaceAsync(workspace);
            FocusComposer();
        }
    }

    internal async void OnWorkspaceSidebarClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_pinnedDragSkipClick)
        {
            _pinnedDragSkipClick = false;
            return;
        }

        if (sender is not Button { DataContext: WorkspaceItemViewModel workspace })
        {
            return;
        }

        if (workspace.IsSelected)
        {
            _viewModel.ToggleWorkspaceExpanded(workspace);
            return;
        }

        _viewModel.Navigate(AppSection.Chat);
        await _viewModel.SelectWorkspaceAsync(workspace);
        FocusComposer();
    }

    internal async void OnNewWorkspaceSessionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: WorkspaceItemViewModel workspace })
        {
            ClosePopup(WorkspaceMenuPopup);
            _viewModel.Navigate(AppSection.Chat);
            await _viewModel.SelectWorkspaceAsync(workspace);
            await _viewModel.NewSessionAsync();
            FocusComposer();
        }
    }

    private void OnWorkspaceMoreClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HidePreviewCards();
        if (GetWorkspace(sender) is not { } workspace || sender is not Control anchor)
        {
            return;
        }

        WorkspaceMenuPopup.DataContext = workspace;
        WorkspaceMenuPopup.PlacementTarget = anchor;
        TogglePopup(WorkspaceMenuPopup);
        eventArgs.Handled = true;
    }

    internal void OnWorkspaceEditClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HidePreviewCards();
        if (GetWorkspace(sender) is not { } workspace)
        {
            return;
        }

        ClosePopup(WorkspaceMenuPopup);
        _viewModel.BeginRenameWorkspace(workspace);
        Dispatcher.UIThread.Post(() =>
        {
            RenameBox.Focus();
            RenameBox.SelectAll();
        }, DispatcherPriority.Background);
    }

    internal void OnToggleWorkspacePinnedClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (WorkspaceMenuPopup.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.ToggleWorkspacePinned(workspace);
        }

        ClosePopup(WorkspaceMenuPopup);
    }

    internal void OnRenameWorkspaceClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (WorkspaceMenuPopup.DataContext is not WorkspaceItemViewModel workspace)
        {
            return;
        }

        ClosePopup(WorkspaceMenuPopup);
        _viewModel.BeginRenameWorkspace(workspace);
        Dispatcher.UIThread.Post(() =>
        {
            RenameBox.Focus();
            RenameBox.SelectAll();
        }, DispatcherPriority.Background);
    }

    internal void OnWorkspaceAgentsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        ClosePopup(WorkspaceMenuPopup);
        if (WorkspaceMenuPopup.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.OpenProjectAgentsEditor(workspace);
        }
    }

    internal void OnArchiveWorkspaceChatsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (WorkspaceMenuPopup.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.ArchiveWorkspaceChats(workspace);
        }

        ClosePopup(WorkspaceMenuPopup);
    }

    private void OnWorkspacePinMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as Control)?.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.ToggleWorkspacePinned(workspace);
        }
    }

    private void OnWorkspaceArchiveMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as Control)?.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.ArchiveWorkspaceChats(workspace);
        }
    }

    private void OnWorkspaceRemoveMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as Control)?.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.RemoveWorkspace(workspace);
        }
    }

    internal void OnRemoveWorkspaceClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (WorkspaceMenuPopup.DataContext is WorkspaceItemViewModel workspace)
        {
            _viewModel.RemoveWorkspace(workspace);
        }

        ClosePopup(WorkspaceMenuPopup);
    }

    private void OnProjectSectionMoreClicked(object? sender, RoutedEventArgs eventArgs)
    {
        EnsureMainOverlays();
        HidePreviewCards();
        if (sender is not Control anchor)
        {
            return;
        }

        if (SectionMenuOverlay.IsVisible)
        {
            CloseProjectSectionMenus();
            eventArgs.Handled = true;
            return;
        }

        var origin = anchor.TranslatePoint(new Point(0, 0), SectionMenuOverlay) ?? new Point(0, 0);
        Canvas.SetLeft(SectionMenuStack, origin.X);
        Canvas.SetTop(SectionMenuStack, origin.Y + anchor.Bounds.Height + 4);
        ProjectSectionSubmenuCard.IsVisible = false;
        SectionMenuOverlay.Opacity = 1;
        SectionMenuOverlay.IsVisible = true;
        eventArgs.Handled = true;
    }

    private void OnPinnedSectionMoreClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HidePreviewCards();
        if (sender is not Control anchor)
        {
            return;
        }

        PinnedSectionMenuPopup.PlacementTarget = anchor;
        TogglePopup(PinnedSectionMenuPopup);
        eventArgs.Handled = true;
    }

    internal void OnPinnedSortRecentClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.SetPinnedSortMode("recent");
        ClosePopup(PinnedSectionMenuPopup);
    }

    internal void OnPinnedSortManualClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.SetPinnedSortMode("manual");
        ClosePopup(PinnedSectionMenuPopup);
    }
}
