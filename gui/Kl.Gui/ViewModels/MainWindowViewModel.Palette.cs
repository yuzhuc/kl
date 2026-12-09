using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Threading.Tasks;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    private bool _isNotificationsVisible;
    private bool _isSearchPaletteOpen;

    public bool IsNotificationsVisible
    {
        get => _isNotificationsVisible;
        private set => SetProperty(ref _isNotificationsVisible, value);
    }

    public bool IsSearchPaletteOpen
    {
        get => _isSearchPaletteOpen;
        private set => SetProperty(ref _isSearchPaletteOpen, value);
    }

    public ObservableCollection<NotificationItemViewModel> Notifications { get; } = [];
    public ObservableCollection<SessionItemViewModel> PaletteSessions { get; } = [];
    public ObservableCollection<PaletteFileGroupViewModel> PaletteFiles { get; } = [];
    public ObservableCollection<PaletteFileGroupViewModel> PaletteTextMatches { get; } = [];
    public bool HasNotifications => Notifications.Count > 0;
    public bool ShowNoNotifications => Notifications.Count == 0;

    private string _paletteFilter = "all";
    private CancellationTokenSource? _paletteSearchCancellation;
    private string _paletteQuery = string.Empty;
    public bool IsPaletteFilterAll => _paletteFilter == "all";
    public bool IsPaletteFilterActions => _paletteFilter == "actions";
    public bool IsPaletteFilterChats => _paletteFilter == "chats";
    public bool IsPaletteFilterFiles => _paletteFilter == "files";
    public bool IsPaletteFilterText => _paletteFilter == "text";
    public bool ShowPaletteActions =>
        _paletteFilter == "actions"
        || (_paletteFilter == "all" && PaletteQuery.Trim().Length == 0);
    public bool ShowPaletteChats => _paletteFilter is "all" or "chats";
    public bool ShowPaletteFiles => _paletteFilter is "all" or "files" && PaletteFiles.Count > 0;
    public bool ShowPaletteText =>
        _paletteFilter == "text" && PaletteTextMatches.Count > 0;
    public bool ShowPaletteEmpty => _paletteFilter switch
    {
        "files" => PaletteFiles.Count == 0,
        "text" => PaletteTextMatches.Count == 0,
        "actions" => false,
        "chats" => PaletteSessions.Count == 0,
        _ => PaletteSessions.Count == 0 && PaletteFiles.Count == 0
    };

    public string PaletteEmptyText => _paletteFilter switch
    {
        "files" => PaletteQuery.Trim().Length < 2 ? Loc.T("输入至少 2 个字符搜索文件") : Loc.T("没有匹配的文件"),
        "text" => PaletteQuery.Trim().Length < 2 ? Loc.T("输入至少 2 个字符搜索文本") : Loc.T("没有匹配的文本"),
        "actions" => string.Empty,
        _ => Loc.T("没有匹配项")
    };

    public void SetPaletteFilter(string filter)
    {
        var value = filter switch
        {
            "actions" => "actions",
            "chats" => "chats",
            "files" => "files",
            "text" => "text",
            _ => "all"
        };
        if (_paletteFilter == value)
        {
            return;
        }

        _paletteFilter = value;
        OnPropertyChanged(nameof(IsPaletteFilterAll));
        OnPropertyChanged(nameof(IsPaletteFilterActions));
        OnPropertyChanged(nameof(IsPaletteFilterChats));
        OnPropertyChanged(nameof(IsPaletteFilterFiles));
        OnPropertyChanged(nameof(IsPaletteFilterText));
        OnPropertyChanged(nameof(ShowPaletteActions));
        OnPropertyChanged(nameof(ShowPaletteChats));
        OnPropertyChanged(nameof(ShowPaletteFiles));
        OnPropertyChanged(nameof(ShowPaletteText));
        OnPropertyChanged(nameof(ShowPaletteEmpty));
        OnPropertyChanged(nameof(PaletteEmptyText));
        RefreshPaletteSessions();
        RefreshPaletteFileSearch();
    }

    public void ToggleNotifications()
    {
        if (!IsNotificationsVisible)
        {
            IsSearchPaletteOpen = false;
            RefreshNotifications();
        }

        IsNotificationsVisible = !IsNotificationsVisible;
    }

    public void OpenSearchPalette()
    {
        IsNotificationsVisible = false;
        IsSearchPaletteOpen = true;
        PaletteQuery = string.Empty;
        SetPaletteFilter("all");
        OnPropertyChanged(nameof(ShowPaletteActions));
        RefreshPaletteSessions();
        WorkspaceFileIndex.Warm(WorkspacePath);
    }

    public void CloseSearchPalette()
    {
        IsSearchPaletteOpen = false;
        // The running search observes the cancel and disposes its own CTS.
        try
        {
            _paletteSearchCancellation?.Cancel();
        }
        catch (ObjectDisposedException)
        {
            // Already finished and disposed its own CTS.
        }
        if (PaletteFiles.Count > 0 || PaletteTextMatches.Count > 0)
        {
            PaletteFiles.Clear();
            PaletteTextMatches.Clear();
            RaisePaletteSearchVisibility();
        }
    }

    private string _notificationFilter = "priority";

    public bool IsNotificationFilterPriority => _notificationFilter == "priority";
    public bool IsNotificationFilterPinned => _notificationFilter == "pinned";
    public bool IsNotificationFilterAutomations => _notificationFilter == "automations";

    public void SetNotificationFilter(string filter)
    {
        _notificationFilter = filter is "priority" or "pinned" or "automations" ? filter : "priority";
        _state.NotificationFilter = _notificationFilter;
        SaveState();
        OnPropertyChanged(nameof(IsNotificationFilterPriority));
        OnPropertyChanged(nameof(IsNotificationFilterPinned));
        OnPropertyChanged(nameof(IsNotificationFilterAutomations));
        RefreshNotifications();
    }

    public void MarkAllNotificationsRead()
    {
        Notifications.Clear();
        OnPropertyChanged(nameof(HasNotifications));
        OnPropertyChanged(nameof(ShowNoNotifications));
    }

    public void ArchiveNotificationSessions()
    {
        foreach (var notification in Notifications.ToList())
        {
            notification.Session.IsArchived = true;
        }

        RefreshNotifications();
        RefreshRecentSessions();
        SaveState();
    }

    public void RefreshNotifications()
    {
        Notifications.Clear();
        var today = DateTimeOffset.Now.Date;
        var sessions = Workspaces
            .SelectMany(workspace => workspace.Sessions)
            .Where(session => !session.IsArchived)
            .Where(session => _notificationFilter switch
            {
                "pinned" => session.IsPinned,
                "automations" => false,
                _ => true
            })
            .OrderByDescending(session => session.State.UpdatedAt)
            .Take(12)
            .ToList();
        string? lastGroup = null;
        foreach (var session in sessions)
        {
            var date = session.State.UpdatedAt.ToLocalTime().Date;
            var group = date == today
                ? Loc.T("今天")
                : date == today.AddDays(-1) ? Loc.T("昨天") : date.ToString("MM-dd");
            Notifications.Add(new NotificationItemViewModel(session, group, group != lastGroup));
            lastGroup = group;
        }

        OnPropertyChanged(nameof(HasNotifications));
        OnPropertyChanged(nameof(ShowNoNotifications));
    }

    /// <summary>Debounced palette file search; file names first, contents only on demand.</summary>
    public void RefreshPaletteFileSearch() => _ = RefreshPaletteFileSearchAsync();

    public async Task RefreshPaletteFileSearchAsync()
    {
        var previous = _paletteSearchCancellation;
        _paletteSearchCancellation = null;
        // Cancel only; disposing here can make the pending Task.Delay throw.
        try
        {
            previous?.Cancel();
        }
        catch (ObjectDisposedException)
        {
            // Already finished and disposed its own CTS.
        }

        if (!IsSearchPaletteOpen)
        {
            return;
        }

        if (PaletteFiles.Count > 0 || PaletteTextMatches.Count > 0)
        {
            PaletteFiles.Clear();
            PaletteTextMatches.Clear();
        }

        RaisePaletteSearchVisibility();

        var query = PaletteQuery.Trim();
        if (query.Length < 2)
        {
            return;
        }

        var wantsNames = _paletteFilter is "all" or "files";
        var wantsContent = _paletteFilter == "text";
        if (!wantsNames && !wantsContent)
        {
            return;
        }

        var cancellation = new CancellationTokenSource();
        // Kept until a newer search replaces it, so a late dispatch can tell it is stale.
        _paletteSearchCancellation = cancellation;
        var workspace = WorkspacePath;
        try
        {
            await Task.Delay(90, cancellation.Token).ConfigureAwait(false);
            var files = WorkspaceFileIndex.Files(workspace);
            var nameMatches = wantsNames
                ? WorkspaceFileIndex.MatchPaths(files, query, 12)
                : Array.Empty<string>();
            if (!cancellation.IsCancellationRequested)
            {
                _dispatch(() =>
                {
                    // Still the newest search? A newer one replaces the field.
                    if (cancellation.IsCancellationRequested
                        || !ReferenceEquals(_paletteSearchCancellation, cancellation))
                    {
                        return;
                    }

                    PaletteFiles.Clear();
                    foreach (var path in nameMatches)
                    {
                        PaletteFiles.Add(new PaletteFileGroupViewModel(
                            path,
                            Array.Empty<PaletteLineMatch>(),
                            query));
                    }

                    RaisePaletteSearchVisibility();
                });
            }

            if (!wantsContent)
            {
                return;
            }

            await Task.Delay(130, cancellation.Token).ConfigureAwait(false);
            var textMatches = WorkspaceFileIndex.SearchContents(
                workspace, files, query, 6, 3, cancellation.Token);
            if (cancellation.IsCancellationRequested)
            {
                return;
            }

            _dispatch(() =>
            {
                if (cancellation.IsCancellationRequested
                    || !ReferenceEquals(_paletteSearchCancellation, cancellation))
                {
                    return;
                }

                PaletteTextMatches.Clear();
                foreach (var (relativePath, lines) in textMatches)
                {
                    PaletteTextMatches.Add(new PaletteFileGroupViewModel(relativePath, lines, query));
                }

                RaisePaletteSearchVisibility();
            });
        }
        catch (OperationCanceledException)
        {
            // Superseded by a newer query or filter.
        }
        finally
        {
            cancellation.Dispose();
        }
    }

    private void RaisePaletteSearchVisibility()
    {
        OnPropertyChanged(nameof(ShowPaletteFiles));
        OnPropertyChanged(nameof(ShowPaletteText));
        OnPropertyChanged(nameof(ShowPaletteEmpty));
        OnPropertyChanged(nameof(PaletteEmptyText));
    }

    public void RefreshPaletteSessions()
    {
        var query = PaletteQuery.Trim();
        // Core owns history, so only the open session's loaded transcript can match.
        var activeMatches = query.Length > 0
            && _activeSession is not null
            && Messages.Any(item => item.Text.Contains(query, StringComparison.CurrentCultureIgnoreCase)
                || item.Detail.Contains(query, StringComparison.CurrentCultureIgnoreCase));

        var list = Workspaces
            .SelectMany(workspace => workspace.Sessions)
            .Where(session => !session.IsArchived)
            .Where(session => query.Length == 0
                || session.Matches(query)
                || (activeMatches && session.Id == _activeSession!.Id))
            .OrderByDescending(session => session.State.UpdatedAt)
            .Take(8)
            .ToList();
        SyncList(PaletteSessions, list);
        OnPropertyChanged(nameof(ShowPaletteEmpty));
        OnPropertyChanged(nameof(PaletteEmptyText));
    }
}
