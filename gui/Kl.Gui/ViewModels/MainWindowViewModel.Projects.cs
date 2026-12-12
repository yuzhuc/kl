using System.Collections.ObjectModel;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    private string _projectSearch = string.Empty;
    private bool _isProjectSortAscending;

    /// <summary>Projects page rows: workspaces filtered by search, sorted by activity.</summary>
    public ObservableCollection<WorkspaceItemViewModel> ProjectRows { get; } = [];

    public string ProjectSearch
    {
        get => _projectSearch;
        set
        {
            if (SetProperty(ref _projectSearch, value))
            {
                RebuildProjectRows();
            }
        }
    }

    public bool IsProjectSortAscending
    {
        get => _isProjectSortAscending;
        private set
        {
            if (SetProperty(ref _isProjectSortAscending, value))
            {
                OnPropertyChanged(nameof(IsProjectSortDescending));
                RebuildProjectRows();
            }
        }
    }

    public bool IsProjectSortDescending => !IsProjectSortAscending;

    public void ToggleProjectSort() => IsProjectSortAscending = !IsProjectSortAscending;

    public bool ShowNoProjectMatches => ProjectRows.Count == 0 && _projectSearch.Trim().Length > 0;

    public bool ShowNoProjects => ProjectRows.Count == 0 && _projectSearch.Trim().Length == 0;

    public void RebuildProjectRows()
    {
        var query = _projectSearch.Trim();
        var rows = Workspaces
            .Where(workspace => query.Length == 0
                || workspace.Name.Contains(query, StringComparison.CurrentCultureIgnoreCase)
                || workspace.Path.Contains(query, StringComparison.CurrentCultureIgnoreCase))
            .ToList();
        rows.Sort((left, right) =>
        {
            var comparison = DateTimeOffset.Compare(left.ProjectsUpdatedAt, right.ProjectsUpdatedAt);
            return IsProjectSortAscending ? comparison : -comparison;
        });
        ProjectRows.Clear();
        foreach (var row in rows)
        {
            ProjectRows.Add(row);
        }

        OnPropertyChanged(nameof(ShowNoProjectMatches));
        OnPropertyChanged(nameof(ShowNoProjects));
    }
}
