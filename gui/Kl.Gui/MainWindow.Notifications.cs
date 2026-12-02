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

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private CancellationTokenSource? _toastCts;
    private int _paletteSelection = -1;

    internal void ShowToast(string message, bool isError = false)
    {
        EnsureMainOverlays();
        if (string.IsNullOrWhiteSpace(message))
        {
            return;
        }

        _toastCts?.Cancel();
        _toastCts?.Dispose();
        _toastCts = new CancellationTokenSource();
        if (_viewModel.ReduceMotion)
        {
            ToastHost.Transitions = null;
        }
        else
        {
            ToastHost.Transitions =
            [
                new DoubleTransition
                {
                    Property = Visual.OpacityProperty,
                    Duration = TimeSpan.FromMilliseconds(150),
                    Easing = new CubicEaseOut()
                }
            ];
        }

        ToastText.Text = message;
        Avalonia.Automation.AutomationProperties.SetName(ToastText, message);
        var application = Application.Current;
        var variant = ActualThemeVariant;
        ToastIcon.Stroke = application is not null
            && application.TryFindResource(isError ? "ErrorText" : "SuccessGreen", variant, out var brush)
            && brush is IBrush iconBrush
                ? iconBrush
                : new SolidColorBrush(isError ? Colors.IndianRed : Colors.LimeGreen);
        if (application is not null
            && application.TryFindResource(isError ? "WarningIcon" : "CheckIcon", variant, out var icon)
            && icon is Geometry iconGeometry)
        {
            ToastIcon.Data = iconGeometry;
        }
        ToastHost.RenderTransform = _viewModel.ReduceMotion
            ? TransformOperations.Identity
            : TransformOperations.Parse("translate(0px,8px)");
        ToastHost.Opacity = _viewModel.ReduceMotion ? 1 : 0;
        ToastHost.IsVisible = !_viewModel.ReduceMotion;
        if (_viewModel.ReduceMotion)
        {
            Dispatcher.UIThread.Post(() => ToastHost.IsVisible = true, DispatcherPriority.Render);
        }
        else
        {
            Dispatcher.UIThread.Post(() =>
            {
                ToastHost.RenderTransform = TransformOperations.Parse("translate(0px,0px)");
                ToastHost.Opacity = 1;
            }, DispatcherPriority.Render);
        }

        ScheduleToastDismissal(_toastCts.Token);
    }

    internal void DismissToast()
    {
        if (_mainOverlays is null)
        {
            return;
        }
        _toastCts?.Cancel();
        _toastCts?.Dispose();
        _toastCts = null;
        ToastHost.Opacity = 0;
        ToastHost.IsVisible = false;
    }

    private void ScheduleToastDismissal(CancellationToken token)
    {
        DispatcherTimer.RunOnce(() =>
        {
            if (token.IsCancellationRequested)
            {
                return;
            }

            ToastHost.Opacity = 0;
            ToastHost.IsVisible = false;
            _toastCts = null;
        }, TimeSpan.FromMilliseconds(_viewModel.ReduceMotion ? 1600 : 3200));
    }

    private void OnNotificationsButtonClicked(object? sender, RoutedEventArgs eventArgs)
    {
        DismissToast();
        _viewModel.CloseSearchPalette();
        _viewModel.ToggleNotifications();
    }

    private void OnSearchButtonClicked(object? sender, RoutedEventArgs eventArgs)
    {
        CaptureFocusReturn(ref _paletteFocusReturn);
        _paletteSelection = -1;
        _viewModel.OpenSearchPalette();
        Dispatcher.UIThread.Post(() =>
        {
            PaletteSearchBox.Focus();
            PaletteSearchBox.SelectAll();
        }, DispatcherPriority.Background);
    }

    private void OnNotificationMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        HidePreviewCards();
        if (sender is not Control anchor)
        {
            return;
        }

        NotificationMenuPopup.PlacementTarget = anchor;
        TogglePopup(NotificationMenuPopup);
        eventArgs.Handled = true;
    }

    internal void OnNotificationFilterClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string filter })
        {
            _viewModel.SetNotificationFilter(filter);
        }

        ClosePopup(NotificationMenuPopup);
    }

    internal void OnMarkAllNotificationsReadClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.MarkAllNotificationsRead();
        ClosePopup(NotificationMenuPopup);
    }

    internal void OnArchiveNotificationsClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.ArchiveNotificationSessions();
        ClosePopup(NotificationMenuPopup);
    }

    private async void OnNotificationClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: NotificationItemViewModel notification })
        {
            _viewModel.ToggleNotifications();
            await OpenPaletteSessionAsync(notification.Session);
        }
    }

    internal void OnPaletteFilterClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { Tag: string filter })
        {
            _viewModel.SetPaletteFilter(filter);
        }
    }

    internal async void OnPaletteNewChatClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.CloseSearchPalette();
        _viewModel.Navigate(AppSection.Chat);
        await _viewModel.NewSessionAsync();
        FocusComposer();
    }

    internal async void OnPaletteOpenFolderClicked(object? sender, RoutedEventArgs eventArgs)
    {
        _viewModel.CloseSearchPalette();
        await PickWorkspaceAsync();
    }

    internal void OnPaletteFileClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { Tag: PaletteFileGroupViewModel file })
        {
            InsertPaletteMention(file.RelativePath);
        }
    }

    internal void OnPaletteTextLineClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { Tag: PaletteLineViewModel line })
        {
            InsertPaletteMention(line.RelativePath);
        }
    }

    /// <summary>Palette file results become @-mentions so the next prompt can cite them.</summary>
    private void InsertPaletteMention(string relativePath)
    {
        var mention = "@" + relativePath.Replace('\\', '/') + " ";
        var composer = _viewModel.Composer;
        _viewModel.Composer = string.IsNullOrWhiteSpace(composer)
            ? mention
            : composer.TrimEnd() + " " + mention;
        _viewModel.CloseSearchPalette();
        _viewModel.Navigate(AppSection.Chat);
        Dispatcher.UIThread.Post(FocusComposer, DispatcherPriority.Background);
    }

    internal async void OnPaletteSessionClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (GetSession(sender) is { } session)
        {
            _viewModel.CloseSearchPalette();
            await OpenPaletteSessionAsync(session);
        }
    }

    private async Task OpenPaletteSessionAsync(SessionItemViewModel session)
    {
        _viewModel.Navigate(AppSection.Chat);
        await _viewModel.OpenSessionAsync(session);
        FocusComposer();
    }

    internal void OnPaletteSearchKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        switch (eventArgs.Key)
        {
            case Key.Escape:
                _viewModel.CloseSearchPalette();
                RestoreFocusReturn(_paletteFocusReturn);
                eventArgs.Handled = true;
                return;
            case Key.Down:
                MovePaletteSelection(1);
                eventArgs.Handled = true;
                return;
            case Key.Up:
                MovePaletteSelection(-1);
                eventArgs.Handled = true;
                return;
            case Key.Enter:
                if (ActivatePaletteSelection())
                {
                    eventArgs.Handled = true;
                }
                return;
        }
    }

    internal void OnPaletteSearchTextChanged(object? sender, TextChangedEventArgs eventArgs) =>
        ClearPaletteSelection();

    private List<Button> PaletteRows()
    {
        if (PaletteResultsPanel is null)
        {
            return [];
        }

        PaletteResultsPanel.UpdateLayout();
        return PaletteResultsPanel.GetVisualDescendants()
            .OfType<Button>()
            .Where(button => button.Classes.Contains("palette-row") && button.IsEffectivelyVisible)
            .ToList();
    }

    private void ClearPaletteSelection()
    {
        foreach (var row in PaletteRows())
        {
            row.Classes.Set("selected", false);
        }
        _paletteSelection = -1;
    }

    private void MovePaletteSelection(int delta)
    {
        var rows = PaletteRows();
        if (rows.Count == 0)
        {
            ClearPaletteSelection();
            return;
        }

        _paletteSelection = _paletteSelection < 0
            ? (delta > 0 ? 0 : rows.Count - 1)
            : (_paletteSelection + delta + rows.Count) % rows.Count;
        ApplyPaletteSelection(rows);
    }

    private void ApplyPaletteSelection(List<Button> rows)
    {
        for (var index = 0; index < rows.Count; index++)
        {
            rows[index].Classes.Set("selected", index == _paletteSelection);
        }

        if (_paletteSelection >= 0 && _paletteSelection < rows.Count)
        {
            rows[_paletteSelection].BringIntoView();
        }
    }

    private bool ActivatePaletteSelection()
    {
        var rows = PaletteRows();
        if (rows.Count == 0)
        {
            return false;
        }

        _paletteSelection = _paletteSelection < 0
            ? 0
            : Math.Clamp(_paletteSelection, 0, rows.Count - 1);
        ApplyPaletteSelection(rows);
        rows[_paletteSelection].RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        return true;
    }

    internal void OnPaletteBackdropPressed(object? sender, PointerPressedEventArgs eventArgs)
    {
        if (ReferenceEquals(eventArgs.Source, sender))
        {
            _viewModel.CloseSearchPalette();
        }
    }

    private void OnExitClicked(object? sender, RoutedEventArgs eventArgs) => _ = ExitBackgroundAsync();

    private async void OnRegenerateMessageClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ChatItemViewModel item })
        {
            await _viewModel.RegenerateAsync(item);
        }
    }

    private async void OnResendUserMessageClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Control { DataContext: ChatItemViewModel item })
        {
            await _viewModel.ResendUserAsync(item);
        }
    }

    private void OnCancelEditMessageClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CancelEditUserMessage();

    private void OnEditUserMessageClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: ChatItemViewModel item })
        {
            _viewModel.BeginEditUserMessage(item);
            FocusComposer();
        }
    }

    private static SessionItemViewModel? GetSession(object? sender) =>
        sender is Control control
            ? control.Tag as SessionItemViewModel ?? control.DataContext as SessionItemViewModel
            : null;

    private static WorkspaceItemViewModel? GetWorkspace(object? sender) =>
        (sender as Control)?.DataContext as WorkspaceItemViewModel;

    private static AutomationItemViewModel? GetAutomation(object? sender) =>
        (sender as Control)?.DataContext as AutomationItemViewModel;
}
