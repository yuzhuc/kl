using System.Collections.ObjectModel;

namespace Kl.Gui.ViewModels;

/// <summary>Chat session tabs shown in the window title bar.</summary>
public sealed partial class MainWindowViewModel : ObservableObject
{
    public ObservableCollection<SessionItemViewModel> SessionTabs { get; } = [];

    public bool HasSessionTabs => SessionTabs.Count > 0;

    public async Task ActivateSessionTabAsync(SessionItemViewModel session)
    {
        if (session.IsSelected)
        {
            return;
        }

        if (!Workspaces.SelectMany(workspace => workspace.Sessions).Contains(session))
        {
            RemoveSessionTabs(tab => ReferenceEquals(tab, session));
            return;
        }

        await OpenSessionAsync(session);
    }

    public async Task CloseSessionTabAsync(SessionItemViewModel session)
    {
        // Switching sessions mid-turn would kill the running turn.
        if (IsBusy || IsCoreBusy)
        {
            return;
        }

        var index = SessionTabs.IndexOf(session);
        if (index < 0)
        {
            return;
        }

        SessionTabs.Remove(session);
        RaiseSessionTabsChanged();
        if (!session.IsSelected)
        {
            return;
        }

        var next = SessionTabs.Count == 0
            ? null
            : SessionTabs[Math.Min(index, SessionTabs.Count - 1)];
        if (next is not null)
        {
            await OpenSessionAsync(next);
            return;
        }

        await NewSessionAsync();
    }

    /// <summary>Shows saved sessions as unselected launchers without opening their transcripts.</summary>
    private void SeedStartupSessionTabs()
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var workspace in Workspaces)
        {
            foreach (var state in workspace.State.Sessions)
            {
                if (string.IsNullOrWhiteSpace(state.Id)
                    || state.IsArchived
                    || !seen.Add(state.Id))
                {
                    continue;
                }

                var item = workspace.Sessions.FirstOrDefault(candidate => candidate.Id == state.Id);
                if (item is not null)
                {
                    SessionTabs.Add(item);
                }
            }
        }

        RaiseSessionTabsChanged();
    }

    /// <summary>Adds a tab for the active session; a fresh draft has no tab.</summary>
    private void SyncSessionTabs()
    {
        if (_activeSessionItem is null)
        {
            return;
        }

        if (!SessionTabs.Contains(_activeSessionItem))
        {
            SessionTabs.Add(_activeSessionItem);
        }

        RaiseSessionTabsChanged();
    }

    /// <summary>Re-maps tabs by session id after a Core sync recreates the session items.</summary>
    private void RestoreSessionTabs(IReadOnlyList<string> ids)
    {
        var sessions = Workspaces
            .SelectMany(workspace => workspace.Sessions)
            .GroupBy(item => item.Id, StringComparer.Ordinal)
            .ToDictionary(group => group.Key, group => group.First(), StringComparer.Ordinal);

        SessionTabs.Clear();
        foreach (var id in ids)
        {
            if (sessions.TryGetValue(id, out var item))
            {
                SessionTabs.Add(item);
            }
        }

        if (_activeSessionItem is not null && !SessionTabs.Contains(_activeSessionItem))
        {
            SessionTabs.Add(_activeSessionItem);
        }

        RaiseSessionTabsChanged();
    }

    private void RemoveSessionTabs(Func<SessionItemViewModel, bool> predicate)
    {
        var removed = false;
        foreach (var tab in SessionTabs.Where(predicate).ToList())
        {
            SessionTabs.Remove(tab);
            removed = true;
        }

        if (removed)
        {
            RaiseSessionTabsChanged();
        }
    }

    private void RaiseSessionTabsChanged() =>
        OnPropertyChanged(nameof(HasSessionTabs));
}
