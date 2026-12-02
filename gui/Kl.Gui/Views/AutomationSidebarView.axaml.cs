using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class AutomationSidebarView : UserControl
{
    public AutomationSidebarView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnNavAutomationClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnNavAutomationClicked(sender, eventArgs);
}
