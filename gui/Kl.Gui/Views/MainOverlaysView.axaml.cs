using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Cold-start split: dialogs, palette, previews and toast parse after first frame.</summary>
public partial class MainOverlaysView : UserControl
{
    public MainOverlaysView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnCancelCloseClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCancelCloseClicked(sender, eventArgs);
    private void OnCancelWorktreeDeleteClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCancelWorktreeDeleteClicked(sender, eventArgs);
    private void OnCleanupDeleteClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCleanupDeleteClicked(sender, eventArgs);
    private void OnCloseAgentsEditorClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCloseAgentsEditorClicked(sender, eventArgs);
    private void OnCloseCleanupDialogClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCloseCleanupDialogClicked(sender, eventArgs);
    private void OnCloseDialogClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCloseDialogClicked(sender, eventArgs);
    private void OnConfirmCloseClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnConfirmCloseClicked(sender, eventArgs);
    private void OnConfirmDeleteAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnConfirmDeleteAutomationClicked(sender, eventArgs);
    private void OnConfirmDeleteClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnConfirmDeleteClicked(sender, eventArgs);
    private void OnConfirmRenameClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnConfirmRenameClicked(sender, eventArgs);
    private void OnConfirmWorktreeDeleteClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnConfirmWorktreeDeleteClicked(sender, eventArgs);
    private void OnCreateProjectBrowseClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCreateProjectBrowseClicked(sender, eventArgs);
    private void OnCreateProjectCancelClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCreateProjectCancelClicked(sender, eventArgs);
    private void OnCreateProjectConfirmClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnCreateProjectConfirmClicked(sender, eventArgs);
    private void OnEditProjectAddFolderClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnEditProjectAddFolderClicked(sender, eventArgs);
    private void OnGroupByProjectClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnGroupByProjectClicked(sender, eventArgs);
    private void OnMergeDisplayClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnMergeDisplayClicked(sender, eventArgs);
    private void OnOrganizeSidebarRowClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnOrganizeSidebarRowClicked(sender, eventArgs);
    private void OnOrganizeSidebarRowEntered(object? sender, PointerEventArgs eventArgs) => Host!.OnOrganizeSidebarRowEntered(sender, eventArgs);
    private void OnPaletteBackdropPressed(object? sender, PointerPressedEventArgs eventArgs) => Host!.OnPaletteBackdropPressed(sender, eventArgs);
    private void OnPaletteFileClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteFileClicked(sender, eventArgs);
    private void OnPaletteFilterClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteFilterClicked(sender, eventArgs);
    private void OnPaletteNewChatClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteNewChatClicked(sender, eventArgs);
    private void OnPaletteOpenFolderClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteOpenFolderClicked(sender, eventArgs);
    private void OnPaletteSearchKeyDown(object? sender, KeyEventArgs eventArgs) => Host!.OnPaletteSearchKeyDown(sender, eventArgs);
    private void OnPaletteSearchTextChanged(object? sender, TextChangedEventArgs eventArgs) => Host!.OnPaletteSearchTextChanged(sender, eventArgs);
    private void OnPaletteSessionClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteSessionClicked(sender, eventArgs);
    private void OnPaletteTextLineClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPaletteTextLineClicked(sender, eventArgs);
    private void OnPreviewCardPointerEntered(object? sender, PointerEventArgs eventArgs) => Host!.OnPreviewCardPointerEntered(sender, eventArgs);
    private void OnPreviewCardPointerExited(object? sender, PointerEventArgs eventArgs) => Host!.OnPreviewCardPointerExited(sender, eventArgs);
    private void OnProjectSectionMenuCardPointerExited(object? sender, PointerEventArgs eventArgs) => Host!.OnProjectSectionMenuCardPointerExited(sender, eventArgs);
    private void OnProjectSectionMenuPointerMoved(object? sender, PointerEventArgs eventArgs) => Host!.OnProjectSectionMenuPointerMoved(sender, eventArgs);
    private void OnProjectSectionMenuRowExited(object? sender, PointerEventArgs eventArgs) => Host!.OnProjectSectionMenuRowExited(sender, eventArgs);
    private void OnProjectSectionSubmenuPointerEntered(object? sender, PointerEventArgs eventArgs) => Host!.OnProjectSectionSubmenuPointerEntered(sender, eventArgs);
    private void OnProjectSectionSubmenuPointerExited(object? sender, PointerEventArgs eventArgs) => Host!.OnProjectSectionSubmenuPointerExited(sender, eventArgs);
    private void OnRemoveWorkspaceFromDialogClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnRemoveWorkspaceFromDialogClicked(sender, eventArgs);
    private void OnRenameKeyDown(object? sender, KeyEventArgs eventArgs) => Host!.OnRenameKeyDown(sender, eventArgs);
    private void OnSaveAgentsClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSaveAgentsClicked(sender, eventArgs);
    private void OnSaveAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSaveAutomationClicked(sender, eventArgs);
    private void OnSectionMenuDismissPressed(object? sender, PointerPressedEventArgs eventArgs) => Host!.OnSectionMenuDismissPressed(sender, eventArgs);
    private void OnSessionSortRowClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSessionSortRowClicked(sender, eventArgs);
    private void OnSessionSortRowEntered(object? sender, PointerEventArgs eventArgs) => Host!.OnSessionSortRowEntered(sender, eventArgs);
    private void OnSortByCreatedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSortByCreatedClicked(sender, eventArgs);
    private void OnSortByUpdatedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSortByUpdatedClicked(sender, eventArgs);
    private void OnWorkspaceEditClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnWorkspaceEditClicked(sender, eventArgs);
    private void OnMoreMenuPointerEntered(object? sender, PointerEventArgs eventArgs) => Host!.OnMoreMenuPointerEntered(sender, eventArgs);
    private void OnMoreMenuPointerExited(object? sender, PointerEventArgs eventArgs) => Host!.OnMoreMenuPointerExited(sender, eventArgs);
    private void OnChatModeMenuClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnChatModeMenuClicked(sender, eventArgs);
    private void OnWorkModeMenuClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnWorkModeMenuClicked(sender, eventArgs);
    private void OnNotificationFilterClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnNotificationFilterClicked(sender, eventArgs);
    private void OnMarkAllNotificationsReadClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnMarkAllNotificationsReadClicked(sender, eventArgs);
    private void OnArchiveNotificationsClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnArchiveNotificationsClicked(sender, eventArgs);
    private void OnToggleWorkspacePinnedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnToggleWorkspacePinnedClicked(sender, eventArgs);
    private void OnNewWorkspaceSessionClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnNewWorkspaceSessionClicked(sender, eventArgs);
    private void OnRenameWorkspaceClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnRenameWorkspaceClicked(sender, eventArgs);
    private void OnWorkspaceAgentsClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnWorkspaceAgentsClicked(sender, eventArgs);
    private void OnArchiveWorkspaceChatsClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnArchiveWorkspaceChatsClicked(sender, eventArgs);
    private void OnRemoveWorkspaceClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnRemoveWorkspaceClicked(sender, eventArgs);
    private void OnPinnedSortRecentClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPinnedSortRecentClicked(sender, eventArgs);
    private void OnPinnedSortManualClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPinnedSortManualClicked(sender, eventArgs);
    private void OnMoreProjectClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnMoreProjectClicked(sender, eventArgs);
    private void OnToggleAddProjectPinnedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnToggleAddProjectPinnedClicked(sender, eventArgs);
    private void OnMoreCodeReviewClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnMoreCodeReviewClicked(sender, eventArgs);
    private void OnToggleCodeReviewPinnedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnToggleCodeReviewPinnedClicked(sender, eventArgs);
    private void OnMorePopupOpened(object? sender, EventArgs eventArgs) => Host!.OnMorePopupOpened(sender, eventArgs);
    private void OnMorePopupClosed(object? sender, EventArgs eventArgs) => Host!.OnMorePopupClosed(sender, eventArgs);
    private void OnAutomationRepeatClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationRepeatClicked(sender, eventArgs);
    private void OnAutomationRepeatPicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationRepeatPicked(sender, eventArgs);
    private void OnAutomationTimeClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationTimeClicked(sender, eventArgs);
    private void OnAutomationTimePicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationTimePicked(sender, eventArgs);
    private void OnAutomationAdvancedClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationAdvancedClicked(sender, eventArgs);
    private void OnAutomationNotifyClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationNotifyClicked(sender, eventArgs);
    private void OnAutomationNotifyPicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationNotifyPicked(sender, eventArgs);
    private void OnAutomationModelClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAutomationModelClicked(sender, eventArgs);
}
