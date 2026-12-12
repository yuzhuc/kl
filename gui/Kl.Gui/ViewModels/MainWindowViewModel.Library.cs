using System.Collections.ObjectModel;
using Kl.Gui.Models;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public enum LibraryTab
{
    Recommended,
    Favorites,
    Folders,
    Images,
    All
}

public sealed partial class MainWindowViewModel : ObservableObject
{
    private static readonly string[] ImageExtensions = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg"];

    private LibraryTab _selectedLibraryTab = LibraryTab.Recommended;
    private bool _isLibraryGridView;
    private string _librarySearch = string.Empty;
    private string _librarySortMode = "activity";
    private string _libraryTypeFilter = "all";
    private LibraryItemViewModel? _selectedLibraryItem;
    private bool _isLibraryViewerOpen;
    private string _libraryViewerQuestion = string.Empty;
    private bool _isLibraryNoteDialogOpen;

    public ObservableCollection<LibraryItemViewModel> VisibleLibraryItems { get; } = [];

    public LibraryTab SelectedLibraryTab
    {
        get => _selectedLibraryTab;
        private set
        {
            if (SetProperty(ref _selectedLibraryTab, value))
            {
                OnPropertyChanged(nameof(IsLibraryTabRecommended));
                OnPropertyChanged(nameof(IsLibraryTabFavorites));
                OnPropertyChanged(nameof(IsLibraryTabFolders));
                OnPropertyChanged(nameof(IsLibraryTabImages));
                OnPropertyChanged(nameof(IsLibraryTabAll));
                RebuildVisibleLibraryItems();
            }
        }
    }

    public bool IsLibraryTabRecommended => SelectedLibraryTab == LibraryTab.Recommended;
    public bool IsLibraryTabFavorites => SelectedLibraryTab == LibraryTab.Favorites;
    public bool IsLibraryTabFolders => SelectedLibraryTab == LibraryTab.Folders;
    public bool IsLibraryTabImages => SelectedLibraryTab == LibraryTab.Images;
    public bool IsLibraryTabAll => SelectedLibraryTab == LibraryTab.All;

    public void SetLibraryTab(LibraryTab tab) => SelectedLibraryTab = tab;

    public bool IsLibraryGridView
    {
        get => _isLibraryGridView;
        private set
        {
            if (SetProperty(ref _isLibraryGridView, value))
            {
                OnPropertyChanged(nameof(IsLibraryListView));
            }
        }
    }

    public bool IsLibraryListView => !IsLibraryGridView;

    public void SetLibraryGridView(bool grid) => IsLibraryGridView = grid;

    public string LibrarySearch
    {
        get => _librarySearch;
        set
        {
            if (SetProperty(ref _librarySearch, value))
            {
                RebuildVisibleLibraryItems();
            }
        }
    }

    public string LibrarySortMode
    {
        get => _librarySortMode;
        private set
        {
            if (SetProperty(ref _librarySortMode, value))
            {
                OnPropertyChanged(nameof(LibrarySortIsActivity));
                OnPropertyChanged(nameof(LibrarySortIsName));
                OnPropertyChanged(nameof(LibrarySortIsCreated));
                RebuildVisibleLibraryItems();
            }
        }
    }

    public bool LibrarySortIsActivity => LibrarySortMode == "activity";
    public bool LibrarySortIsName => LibrarySortMode == "name";
    public bool LibrarySortIsCreated => LibrarySortMode == "created";

    public void SetLibrarySort(string mode) => LibrarySortMode = mode;

    public string LibraryTypeFilter
    {
        get => _libraryTypeFilter;
        private set
        {
            if (SetProperty(ref _libraryTypeFilter, value))
            {
                OnPropertyChanged(nameof(LibraryFilterIsAll));
                OnPropertyChanged(nameof(LibraryFilterIsNotes));
                OnPropertyChanged(nameof(LibraryFilterIsImages));
                RebuildVisibleLibraryItems();
            }
        }
    }

    public bool LibraryFilterIsAll => LibraryTypeFilter == "all";
    public bool LibraryFilterIsNotes => LibraryTypeFilter == "notes";
    public bool LibraryFilterIsImages => LibraryTypeFilter == "images";

    public void SetLibraryTypeFilter(string filter) => LibraryTypeFilter = filter;

    public bool ShowLibraryEmpty => VisibleLibraryItems.Count == 0;

    public string LibraryTabEmptyText => SelectedLibraryTab switch
    {
        LibraryTab.Favorites => Loc.T("暂无收藏"),
        LibraryTab.Folders => Loc.T("暂无文件夹"),
        LibraryTab.Images => Loc.T("暂无图像"),
        _ => LibraryEmptyText,
    };

    public void RebuildVisibleLibraryItems()
    {
        var query = _librarySearch.Trim();
        var rows = LibraryItems.Where(item => MatchesLibraryTab(item) && MatchesLibraryType(item)
            && (query.Length == 0
                || item.Title.Contains(query, StringComparison.CurrentCultureIgnoreCase)
                || item.Content.Contains(query, StringComparison.CurrentCultureIgnoreCase)));
        rows = LibrarySortMode switch
        {
            "name" => rows.OrderBy(item => item.Title, StringComparer.CurrentCultureIgnoreCase),
            "created" => rows.OrderByDescending(item => item.State.CreatedAt),
            _ => rows.OrderByDescending(item => item.UpdatedAt),
        };
        if (SelectedLibraryTab == LibraryTab.Recommended)
        {
            rows = rows.Take(20);
        }

        VisibleLibraryItems.Clear();
        foreach (var row in rows)
        {
            VisibleLibraryItems.Add(row);
        }

        OnPropertyChanged(nameof(ShowLibraryEmpty));
        OnPropertyChanged(nameof(LibraryTabEmptyText));
        OnPropertyChanged(nameof(SelectedLibraryCount));
        OnPropertyChanged(nameof(ShowLibraryBatchBar));
        OnPropertyChanged(nameof(SelectedLibraryText));
    }

    private bool MatchesLibraryTab(LibraryItemViewModel item) => SelectedLibraryTab switch
    {
        LibraryTab.Favorites => item.IsStarred,
        LibraryTab.Folders => false,
        LibraryTab.Images => IsImageNote(item),
        _ => true,
    };

    private bool MatchesLibraryType(LibraryItemViewModel item) => LibraryTypeFilter switch
    {
        "notes" => !IsImageNote(item),
        "images" => IsImageNote(item),
        _ => true,
    };

    internal static bool IsImageNote(LibraryItemViewModel item) =>
        ImageExtensions.Any(extension => item.Title.EndsWith(extension, StringComparison.OrdinalIgnoreCase));

    public int SelectedLibraryCount => LibraryItems.Count(item => item.IsSelected);

    public bool ShowLibraryBatchBar => SelectedLibraryCount > 0;

    public string SelectedLibraryText => Loc.F("已选 {0} 项", SelectedLibraryCount);

    public void RefreshLibrarySelection()
    {
        OnPropertyChanged(nameof(SelectedLibraryCount));
        OnPropertyChanged(nameof(ShowLibraryBatchBar));
        OnPropertyChanged(nameof(SelectedLibraryText));
    }

    public void DeleteSelectedLibraryItems()
    {
        var selected = LibraryItems.Where(item => item.IsSelected).ToList();
        foreach (var item in selected)
        {
            _state.LibraryItems.Remove(item.State);
            LibraryItems.Remove(item);
        }

        SaveState();
        OnPropertyChanged(nameof(HasLibraryItems));
        RebuildVisibleLibraryItems();
    }


    public void ToggleLibraryStar(LibraryItemViewModel item)
    {
        item.IsStarred = !item.IsStarred;
        SaveState();
        RebuildVisibleLibraryItems();
    }

    public LibraryItemViewModel? SelectedLibraryItem
    {
        get => _selectedLibraryItem;
        private set => SetProperty(ref _selectedLibraryItem, value);
    }

    public bool IsLibraryViewerOpen
    {
        get => _isLibraryViewerOpen;
        private set
        {
            if (SetProperty(ref _isLibraryViewerOpen, value))
            {
                OnPropertyChanged(nameof(ShowLibraryList));
            }
        }
    }

    public bool ShowLibraryList => !IsLibraryViewerOpen;

    public void OpenLibraryViewer(LibraryItemViewModel item)
    {
        SelectedLibraryItem = item;
        LibraryViewerQuestion = string.Empty;
        IsLibraryViewerOpen = true;
    }

    public void CloseLibraryViewer()
    {
        IsLibraryViewerOpen = false;
        SelectedLibraryItem = null;
    }

    public string LibraryViewerQuestion
    {
        get => _libraryViewerQuestion;
        set => SetProperty(ref _libraryViewerQuestion, value);
    }

    /// <summary>Sends the note plus the question to a new chat turn.</summary>
    public void AskAboutLibraryItem()
    {
        if (SelectedLibraryItem is null)
        {
            return;
        }

        var question = LibraryViewerQuestion.Trim();
        var text = question.Length == 0
            ? SelectedLibraryItem.Content
            : SelectedLibraryItem.Content + "\n\n" + question;
        Composer = string.IsNullOrWhiteSpace(Composer) ? text : Composer + "\n" + text;
        CloseLibraryViewer();
        Navigate(AppSection.Chat);
    }

    public bool IsLibraryNoteDialogOpen
    {
        get => _isLibraryNoteDialogOpen;
        private set
        {
            if (SetProperty(ref _isLibraryNoteDialogOpen, value))
            {
                OnPropertyChanged(nameof(IsModalDialogOpen));
            }
        }
    }

    public void OpenLibraryNoteDialog()
    {
        LibraryDraftTitle = string.Empty;
        LibraryDraftContent = string.Empty;
        IsLibraryNoteDialogOpen = true;
    }

    public void CloseLibraryNoteDialog() => IsLibraryNoteDialogOpen = false;

    public void SaveLibraryNote()
    {
        var before = LibraryItems.Count;
        SaveLibraryItem();
        if (LibraryItems.Count > before)
        {
            CloseLibraryNoteDialog();
        }

        RebuildVisibleLibraryItems();
    }

    public async Task ImportLibraryFilesAsync(IEnumerable<string> paths)
    {
        foreach (var path in paths)
        {
            string content;
            try
            {
                using var reader = new StreamReader(path);
                var buffer = new char[100_000];
                var read = await reader.ReadAsync(buffer).ConfigureAwait(true);
                content = new string(buffer, 0, read);
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                continue;
            }

            if (string.IsNullOrWhiteSpace(content))
            {
                continue;
            }

            var state = new LibraryItemState
            {
                Title = Path.GetFileName(path) ?? string.Empty,
                Content = content,
            };
            _state.LibraryItems.Insert(0, state);
            LibraryItems.Insert(0, new LibraryItemViewModel(state));
        }

        SaveState();
        OnPropertyChanged(nameof(HasLibraryItems));
        RebuildVisibleLibraryItems();
    }
}
