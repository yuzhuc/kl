using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Threading;

namespace Kl.Gui;

public partial class MainWindow
{
    private readonly Dictionary<Popup, CancellationTokenSource> _popupFades = [];

    private bool IsPopupOpen(Popup popup) => popup.IsOpen && !_popupFades.ContainsKey(popup);

    internal void OpenPopup(Popup popup, Control? trigger = null)
    {
        CancelPopupFade(popup);
        if (!popup.IsOpen)
        {
            _popupFocusReturn = trigger ?? popup.PlacementTarget as Control
                ?? FocusManager?.GetFocusedElement() as Control;
        }
        popup.IsOpen = true;
        ScheduleAccessibleNames();
        if (popup.Child is Control child)
        {
            // Dynamic popup templates can finish styling after IsOpen changes.
            Dispatcher.UIThread.Post(() => SetMotionTransitions(child, enabled: !_viewModel.ReduceMotion),
                DispatcherPriority.Loaded);
        }
    }

    /// <summary>Fades the card out before closing so menus do not vanish mid-frame.</summary>
    internal void ClosePopup(Popup popup)
    {
        if (_popupFades.ContainsKey(popup))
        {
            return;
        }

        if (!popup.IsOpen)
        {
            CancelPopupFade(popup);
            return;
        }

        // shortcut: Avalonia 12.1.4 Popup has no Closing event, so light-dismiss
        // and placement loss still close immediately; add a Closing hook on upgrade.
        if (_viewModel.ReduceMotion || popup.Child is not Control card)
        {
            popup.IsOpen = false;
            RestoreFocusReturn(_popupFocusReturn);
            return;
        }

        CancelPopupFade(popup);
        var fade = new CancellationTokenSource();
        _popupFades[popup] = fade;
        card.IsHitTestVisible = false;
        // The card's XAML DoubleTransition runs the 100ms fade; the popup closes after.
        card.Opacity = 0;
        _ = ClosePopupAfterFadeAsync(popup, card, fade.Token);
    }

    internal void TogglePopup(Popup popup, Control? trigger = null)
    {
        if (IsPopupOpen(popup))
        {
            ClosePopup(popup);
        }
        else
        {
            if (trigger is null)
            {
                trigger = popup.PlacementTarget as Control ?? FocusManager?.GetFocusedElement() as Control;
            }
            OpenPopup(popup, trigger);
        }
    }

    private async Task ClosePopupAfterFadeAsync(Popup popup, Control card, CancellationToken token)
    {
        await Task.Delay(110).ConfigureAwait(true);
        if (token.IsCancellationRequested)
        {
            return;
        }

        _popupFades.Remove(popup);
        popup.IsOpen = false;
        card.IsHitTestVisible = true;
        RestoreFocusReturn(_popupFocusReturn);
    }

    private void CancelPopupFade(Popup popup)
    {
        if (_popupFades.Remove(popup, out var fade))
        {
            fade.Cancel();
            fade.Dispose();
            if (popup.Child is Control card)
            {
                card.Opacity = 1;
                card.IsHitTestVisible = true;
            }
        }
    }
}
