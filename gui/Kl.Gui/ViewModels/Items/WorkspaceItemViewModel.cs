using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed class WorkspaceItemViewModel : ObservableObject
{
    private bool _isSelected;
    private bool _isVisible = true;
    private bool _isSearchActive;
    private string _pathLabel = string.Empty;

    public WorkspaceItemViewModel(WorkspaceState state)
    {
        State = state;
        Sessions = new ObservableCollection<SessionItemViewModel>(
            state.Sessions
                .OrderByDescending(session => session.UpdatedAt)
                .Select(session => new SessionItemViewModel(this, session)));

        Sessions.CollectionChanged += (_, _) =>
        {
            RefreshPreview();
            OnPropertyChanged(nameof(HasNoSessions));
            RefreshProjectsSessions();
        };
    }

    public WorkspaceState State { get; }
    public ObservableCollection<SessionItemViewModel> Sessions { get; }
    public string Id => State.Id;
    public string Name => State.Name;
    public string Path => State.Path;

    /// <summary>
    /// Shown only when two projects share a name, so the working directory can be
    /// told apart from a same-named sibling (e.g. "kl" vs "kl · D:\kl").
    /// </summary>
    public string PathLabel
    {
        get => _pathLabel;
        private set
        {
            if (SetProperty(ref _pathLabel, value))
            {
                OnPropertyChanged(nameof(HasPathLabel));
            }
        }
    }

    public bool HasPathLabel => !string.IsNullOrEmpty(PathLabel);

    public void SetPathLabel(string value) => PathLabel = value;

    /// <summary>Codex-style project preview details.</summary>
    public string ChatCountLabel => Loc.F("{0} 次聊天", (Sessions.Count));

    public bool HasNoSessions => Sessions.Count == 0;

    public string ParentPath
    {
        get
        {
            try
            {
                var parent = System.IO.Path.GetDirectoryName(State.Path);
                return string.IsNullOrWhiteSpace(parent) ? State.Path : parent;
            }
            catch (ArgumentException)
            {
                return State.Path;
            }
        }
    }

    public bool IsPinned
    {
        get => State.IsPinned;
        set
        {
            if (State.IsPinned == value)
            {
                return;
            }

            State.IsPinned = value;
            OnPropertyChanged();
        }
    }

    public void RefreshName() => OnPropertyChanged(nameof(Name));

    public void RefreshPreview()
    {
        OnPropertyChanged(nameof(ChatCountLabel));
        OnPropertyChanged(nameof(ParentPath));
    }

    /// <summary>Re-orders the nested conversations for "聊天排序方式".</summary>
    public void ApplySessionSort(bool byCreated)
    {
        var ordered = (byCreated
                ? Sessions.OrderByDescending(session => session.State.CreatedAt)
                : Sessions.OrderByDescending(session => session.State.UpdatedAt))
            .ToList();
        for (var index = 0; index < ordered.Count; index++)
        {
            var current = Sessions.IndexOf(ordered[index]);
            if (current != index)
            {
                Sessions.Move(current, index);
            }
        }
    }

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public bool IsVisible
    {
        get => _isVisible;
        set => SetProperty(ref _isVisible, value);
    }

    public bool IsSearchActive
    {
        get => _isSearchActive;
        private set
        {
            if (SetProperty(ref _isSearchActive, value))
            {
                OnPropertyChanged(nameof(ShowSessions));
            }
        }
    }

    public bool IsExpanded
    {
        get => State.IsExpanded;
        set
        {
            if (State.IsExpanded == value)
            {
                return;
            }
            State.IsExpanded = value;
            OnPropertyChanged();
            OnPropertyChanged(nameof(ShowSessions));
        }
    }

    public bool ShowSessions => IsExpanded || IsSearchActive;

    private bool _isProjectsExpanded;
    private bool _showAllProjectsSessions;

    /// <summary>Accordion state on the projects page (independent from the sidebar).</summary>
    public bool IsProjectsExpanded
    {
        get => _isProjectsExpanded;
        set
        {
            if (SetProperty(ref _isProjectsExpanded, value))
            {
                OnPropertyChanged(nameof(IsProjectsCollapsed));
                if (!value)
                {
                    ShowAllProjectsSessions = false;
                }
            }
        }
    }

    public bool IsProjectsCollapsed => !IsProjectsExpanded;

    public bool ShowAllProjectsSessions
    {
        get => _showAllProjectsSessions;
        set
        {
            if (SetProperty(ref _showAllProjectsSessions, value))
            {
                OnPropertyChanged(nameof(ProjectsVisibleSessions));
                OnPropertyChanged(nameof(HasMoreProjectsSessions));
            }
        }
    }

    public void ToggleProjectsExpanded() => IsProjectsExpanded = !IsProjectsExpanded;

    /// <summary>First page of sessions on the projects page; Codex shows ~10 then 展开显示.</summary>
    public IReadOnlyList<SessionItemViewModel> ProjectsVisibleSessions =>
        ShowAllProjectsSessions ? Sessions.ToList() : Sessions.Take(8).ToList();

    public bool HasMoreProjectsSessions => !ShowAllProjectsSessions && Sessions.Count > 8;

    public DateTimeOffset ProjectsUpdatedAt => Sessions.Count == 0
        ? DateTimeOffset.Now
        : Sessions.Max(session => session.State.UpdatedAt);

    public string ProjectsUpdatedLabel => SessionItemViewModel.RelativeLabelFor(ProjectsUpdatedAt);

    public void RefreshProjectsSessions()
    {
        OnPropertyChanged(nameof(ProjectsVisibleSessions));
        OnPropertyChanged(nameof(HasMoreProjectsSessions));
        OnPropertyChanged(nameof(ProjectsUpdatedAt));
        OnPropertyChanged(nameof(ProjectsUpdatedLabel));
    }

    public void ApplySearch(string query, HashSet<SessionItemViewModel>? matches)
    {
        var workspaceMatches = query.Length == 0
            || Name.Contains(query, StringComparison.CurrentCultureIgnoreCase)
            || Path.Contains(query, StringComparison.CurrentCultureIgnoreCase);
        IsSearchActive = query.Length > 0;
        foreach (var session in Sessions)
        {
            session.IsVisible = workspaceMatches || matches is null || matches.Contains(session);
        }
        IsVisible = workspaceMatches || Sessions.Any(session => session.IsVisible);
    }
}
