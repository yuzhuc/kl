using System.IO;
using System.Text;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using Kl.Gui.ViewModels;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    internal void OnLibraryTabClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as Button)?.Tag is string tag && Enum.TryParse<LibraryTab>(tag, out var tab))
        {
            _viewModel.SetLibraryTab(tab);
        }
    }

    internal void OnLibraryFilterClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal void OnLibraryFilterPicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as MenuItem)?.Tag is string tag && tag.Length > 0)
        {
            _viewModel.SetLibraryTypeFilter(tag);
        }
    }

    internal void OnLibraryGridClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SetLibraryGridView(true);

    internal void OnLibraryListClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SetLibraryGridView(false);

    internal void OnLibrarySortClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal void OnLibrarySortPicked(object? sender, RoutedEventArgs eventArgs)
    {
        if ((sender as MenuItem)?.Tag is string tag && tag.Length > 0)
        {
            _viewModel.SetLibrarySort(tag);
        }
    }

    internal void OnLibraryNewClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal async void OnLibraryNewPicked(object? sender, RoutedEventArgs eventArgs)
    {
        var action = (sender as MenuItem)?.Tag as string;
        if (action == "note")
        {
            _viewModel.OpenLibraryNoteDialog();
            return;
        }
        if (action != "import")
        {
            return;
        }
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = Loc.T("导入文件"),
            AllowMultiple = true,
        });
        var paths = new List<string>();
        foreach (var file in files)
        {
            var path = file.TryGetLocalPath();
            if (!string.IsNullOrWhiteSpace(path))
            {
                paths.Add(path);
            }
        }
        if (paths.Count > 0)
        {
            await _viewModel.ImportLibraryFilesAsync(paths);
        }
    }

    internal void OnLibraryRowClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is Button { DataContext: LibraryItemViewModel item })
        {
            _viewModel.OpenLibraryViewer(item);
        }
    }

    internal void OnLibrarySelectionClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.RefreshLibrarySelection();

    internal void OnLibraryRowMenuOpenClicked(object? sender, RoutedEventArgs eventArgs) =>
        OpenButtonMenu(sender);

    internal async void OnLibraryRowMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not MenuItem { DataContext: LibraryItemViewModel item, Tag: string action })
        {
            return;
        }
        switch (action)
        {
            case "star":
                _viewModel.ToggleLibraryStar(item);
                break;
            case "copy":
                await CopyLibraryItemAsync(item);
                break;
            case "delete":
                _viewModel.DeleteLibraryItem(item);
                break;
        }
    }

    internal void OnLibraryBatchDeleteClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.DeleteSelectedLibraryItems();

    internal void OnLibraryViewerCloseClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseLibraryViewer();

    internal async void OnLibraryViewerDownloadClicked(object? sender, RoutedEventArgs eventArgs)
    {
        var item = _viewModel.SelectedLibraryItem;
        if (item is null)
        {
            return;
        }
        var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
        {
            Title = Loc.T("保存文件"),
            SuggestedFileName = item.Title,
        });
        if (file is null)
        {
            return;
        }
        try
        {
            await using var stream = await file.OpenWriteAsync();
            await using var writer = new StreamWriter(stream, Encoding.UTF8);
            await writer.WriteAsync(item.Content);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _viewModel.ReportError(error.Message);
        }
    }

    internal async void OnLibraryViewerShareClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (_viewModel.SelectedLibraryItem is { } item)
        {
            await CopyLibraryItemAsync(item);
        }
    }

    internal void OnLibraryViewerMenuClicked(object? sender, RoutedEventArgs eventArgs)
    {
        if (sender is not MenuItem { Tag: string action })
        {
            return;
        }

        var item = _viewModel.SelectedLibraryItem;
        if (item is null)
        {
            return;
        }
        if (action == "star")
        {
            _viewModel.ToggleLibraryStar(item);
        }
        else if (action == "delete")
        {
            _viewModel.CloseLibraryViewer();
            _viewModel.DeleteLibraryItem(item);
        }
    }

    internal void OnLibraryViewerAskClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.AskAboutLibraryItem();

    internal void OnLibraryViewerQuestionKeyDown(object? sender, KeyEventArgs eventArgs)
    {
        if (eventArgs.Key == Key.Enter)
        {
            _viewModel.AskAboutLibraryItem();
        }
    }

    internal void OnLibraryNoteSaveClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.SaveLibraryNote();

    internal void OnLibraryNoteCancelClicked(object? sender, RoutedEventArgs eventArgs) =>
        _viewModel.CloseLibraryNoteDialog();

    private async Task CopyLibraryItemAsync(LibraryItemViewModel item)
    {
        var clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard is null)
        {
            return;
        }
        try
        {
            await clipboard.SetTextAsync(item.Content);
            ShowToast(Loc.T("已复制"));
        }
        catch (Exception error)
        {
            _viewModel.ReportError(error.Message);
        }
    }
}