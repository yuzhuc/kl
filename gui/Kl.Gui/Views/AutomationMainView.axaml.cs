using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class AutomationMainView : UserControl
{
    public AutomationMainView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnDeleteAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnDeleteAutomationClicked(sender, eventArgs);
    private void OnEditAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnEditAutomationClicked(sender, eventArgs);
    private void OnNewAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnNewAutomationClicked(sender, eventArgs);
    private void OnRunAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnRunAutomationClicked(sender, eventArgs);
    private void OnToggleAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnToggleAutomationClicked(sender, eventArgs);
    private void OnTemplateClicked(object? sender, PointerPressedEventArgs eventArgs) => Host!.OnTemplateClicked(sender, eventArgs);
}
