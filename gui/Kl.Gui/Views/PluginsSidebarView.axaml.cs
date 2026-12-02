using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class PluginsSidebarView : UserControl
{
    public PluginsSidebarView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnPluginsTabClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnPluginsTabClicked(sender, eventArgs);
    private void OnSkillsTabClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnSkillsTabClicked(sender, eventArgs);
    private void OnToggleSearchClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnToggleSearchClicked(sender, eventArgs);
}
