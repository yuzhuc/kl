using System.Collections.Specialized;
using Avalonia;
using Avalonia.Automation;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Threading;
using Avalonia.VisualTree;
using Kl.Gui.ViewModels;
using Kl.Gui.Views;

namespace Kl.Gui;

public partial class MainWindow
{
    private bool _accessibleNamesPending;
    private bool _settingsTitleFocusPending;
    private INotifyCollectionChanged? _namedMessages;
    private INotifyCollectionChanged? _namedAttachments;

    /// <summary>
    /// Icon buttons carry their meaning in a tooltip; mirror it into the automation
    /// name so screen readers announce the same text. Runs after layout, when the
    /// current pane's controls and their localized tooltips exist.
    /// </summary>
    internal void ApplyAccessibleNames()
    {
        // Popup cards live in separate visual trees, so the window sweep misses them.
        foreach (var popup in this.GetLogicalDescendants().OfType<Popup>())
        {
            if (popup.Child is Control child)
            {
                ApplyAccessibleNames(child);
            }
        }

        ApplyAccessibleNames(this);
    }

    private static void ApplyAccessibleNames(Visual root)
    {
        foreach (var control in root.GetVisualDescendants().OfType<Control>())
        {
            if (control is not Button and not ToggleSwitch and not TextBox and not ComboBox)
            {
                continue;
            }

            if (string.IsNullOrWhiteSpace(AutomationProperties.GetName(control))
                && ToolTip.GetTip(control) is string { Length: > 0 } tip)
            {
                AutomationProperties.SetName(control, tip);
            }

            if (control is TextBox or ComboBox or ToggleSwitch
                && string.IsNullOrWhiteSpace(AutomationProperties.GetName(control)))
            {
                var title = control.GetLogicalAncestors()
                    .OfType<Control>()
                    .SelectMany(ancestor => ancestor.GetLogicalDescendants().OfType<TextBlock>())
                    .FirstOrDefault(candidate => candidate.Classes.Contains("settings-title")
                        || candidate.Classes.Contains("settings-key"))?.Text
                    ?? control.GetLogicalAncestors()
                    .OfType<TextBlock>()
                    .FirstOrDefault(candidate => candidate.Classes.Contains("settings-title")
                        || candidate.Classes.Contains("settings-key"))?.Text;
                if (!string.IsNullOrWhiteSpace(title))
                {
                    AutomationProperties.SetName(control, title);
                }
            }
        }
    }

    private Control? _settingsFocusReturn;
    private Control? _paletteFocusReturn;
    private Control? _popupFocusReturn;

    internal void CaptureFocusReturn(ref Control? target)
    {
        if (target is null)
        {
            target = FocusManager?.GetFocusedElement() as Control;
        }
    }

    internal void RestoreFocusReturn(Control? target)
    {
        Dispatcher.UIThread.Post(() =>
        {
            Control? fallback;
            if (_viewModel.IsSettingsOpen)
            {
                fallback = SettingsPanesPanel.GetLogicalDescendants().OfType<Control>()
                    .FirstOrDefault(control => control.IsEffectivelyVisible && control.Focusable);
            }
            else
            {
                fallback = ChatComposerBox.IsEffectivelyVisible
                    ? ChatComposerBox
                    : HeroComposerBox.IsEffectivelyVisible ? HeroComposerBox : SettingsRailButton;
            }
            (target is { IsEffectivelyVisible: true, IsEffectivelyEnabled: true } ? target : fallback)?
                .Focus(NavigationMethod.Tab, KeyModifiers.None);
        }, DispatcherPriority.Loaded);
    }

    internal void WatchAccessibleCollections()
    {
        _namedMessages = _viewModel.Messages;
        _namedMessages.CollectionChanged += OnAccessibleCollectionChanged;
        _namedAttachments = _viewModel.PendingAttachments;
        _namedAttachments.CollectionChanged += OnAccessibleCollectionChanged;
    }

    private void OnAccessibleCollectionChanged(object? sender, NotifyCollectionChangedEventArgs eventArgs) =>
        ScheduleAccessibleNames();

    internal void UnwatchAccessibleCollections()
    {
        if (_namedMessages is not null)
        {
            _namedMessages.CollectionChanged -= OnAccessibleCollectionChanged;
        }
        if (_namedAttachments is not null)
        {
            _namedAttachments.CollectionChanged -= OnAccessibleCollectionChanged;
        }
    }

    internal void ScheduleAccessibleNames()
    {
        _accessibleNamesPending = true;
        Dispatcher.UIThread.Post(() =>
        {
            _accessibleNamesPending = true;
            FlushDeferredAccessibility();
        }, DispatcherPriority.Loaded);
    }

    /// <summary>Deferred work that needs a completed layout pass.</summary>
    private void FlushDeferredAccessibility()
    {
        if (_accessibleNamesPending)
        {
            _accessibleNamesPending = false;
            ApplyAccessibleNames();
        }

        if (!_settingsTitleFocusPending)
        {
            return;
        }

        _settingsTitleFocusPending = false;
        // Inside a layout pass focus is rejected, so move to the next loaded turn.
        Dispatcher.UIThread.Post(FocusSettingsPaneTitle, DispatcherPriority.Loaded);
    }

    private void FocusSettingsPaneTitle()
    {
        // Searching jumps panes while the user types; keep the caret there.
        if (SettingsSearchBox.IsFocused)
        {
            return;
        }

        var heading = SettingsPanesPanel.GetLogicalDescendants()
            .OfType<Control>()
            .FirstOrDefault(control => control.Classes.Contains("settings-heading")
                && control.IsEffectivelyVisible);
        heading?.Focus(NavigationMethod.Unspecified, KeyModifiers.None);
    }
}
