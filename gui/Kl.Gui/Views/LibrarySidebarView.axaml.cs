using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Kl.Gui.Views;

/// <summary>Non-chat page; inflated on first navigation instead of at startup.</summary>
public partial class LibrarySidebarView : UserControl
{
    public LibrarySidebarView()
    {
        InitializeComponent();
    }

    private MainWindow? Host => TopLevel.GetTopLevel(this) as MainWindow;

    private void OnLibraryItemClicked(object? sender, RoutedEventArgs eventArgs) => Host!.OnLibraryItemClicked(sender, eventArgs);
}
