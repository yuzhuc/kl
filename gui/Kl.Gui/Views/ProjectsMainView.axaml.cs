using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class ProjectsMainView : UserControl
{
    public ProjectsMainView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnAddWorkspaceClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnAddWorkspaceClicked(sender, eventArgs);
    private void OnWorkspaceClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnWorkspaceClicked(sender, eventArgs);
}
