using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Cold-start split: the settings page parses on first open, not at startup.</summary>
public partial class SettingsOverlayView : UserControl
{
    public SettingsOverlayView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnSettingsNavClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSettingsNavClicked(sender, eventArgs);
    private void OnSettingsSearchChanged(object? sender, TextChangedEventArgs eventArgs)
    {
        // Text can change before attach or after detach, when there is no host to notify.
        if (Host is { } host)
        {
            host.OnSettingsSearchChanged(sender, eventArgs);
        }
    }
    private void OnSettingsScrollerPointerPressed(object? sender, PointerPressedEventArgs eventArgs) => Host!.OnSettingsScrollerPointerPressed(sender, eventArgs);
    private void OnSettingsNavResizePressed(object? sender, PointerPressedEventArgs eventArgs) => Host!.OnSettingsNavResizePressed(sender, eventArgs);
    private void OnSettingsNavResizeMoved(object? sender, PointerEventArgs eventArgs) => Host!.OnSettingsNavResizeMoved(sender, eventArgs);
    private void OnSettingsNavResizeReleased(object? sender, PointerReleasedEventArgs eventArgs) => Host!.OnSettingsNavResizeReleased(sender, eventArgs);
    private void OnSettingsNavResizeExited(object? sender, PointerEventArgs eventArgs) => Host!.OnSettingsNavResizeExited(sender, eventArgs);
    private void OnOpenPluginDirectoryClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnOpenPluginDirectoryClicked(sender, eventArgs);
    private void OnImportPluginClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnImportPluginClicked(sender, eventArgs);
}
