using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class ProjectsSidebarView : UserControl
{
    public ProjectsSidebarView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnMoreProjectClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnMoreProjectClicked(sender, eventArgs);
}
