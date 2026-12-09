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

public sealed partial class MainWindowViewModel : ObservableObject
{
    private void NormalizeState()
    {
        var pinnedOrderSeed = 0;
        _state.Endpoint = string.IsNullOrWhiteSpace(_state.Endpoint) ? "https://api.deepseek.com" : _state.Endpoint.Trim();
        _state.Model = string.IsNullOrWhiteSpace(_state.Model) ? "deepseek-chat" : _state.Model.Trim();
        // Migrate legacy Chinese labels persisted by older builds.
        _state.PermissionMode = _state.PermissionMode switch
        {
            "完全访问" or "full" => "full", // i18n-keep
            "帮我批准" or "auto" => "auto", // i18n-keep
            "请求批准" or "按需确认" or "ask" => "ask", // i18n-keep
            _ => "full"
        };
        _state.SendShortcut = _state.SendShortcut == "ctrlEnter" ? "ctrlEnter" : "enter";
        _state.CloseWindowAction = _state.CloseWindowAction is "always" or "never" ? _state.CloseWindowAction : "shortcut";
        _state.FileOpenTarget = string.Equals(_state.FileOpenTarget, "vscode", StringComparison.OrdinalIgnoreCase)
            ? "vscode"
            : "system";
        _state.TurnNotifications = _state.TurnNotifications is "always" or "never" ? _state.TurnNotifications : "unfocused";
        _state.AccentColor = AccentColors.Contains(_state.AccentColor, StringComparer.OrdinalIgnoreCase)
            ? _state.AccentColor
            : AccentColors[0];
        _state.ThemeMode = _state.ThemeMode is "light" or "system" ? _state.ThemeMode : "dark";
        _state.LightAccentColor = AccentColors.Contains(_state.LightAccentColor, StringComparer.OrdinalIgnoreCase)
            ? _state.LightAccentColor
            : AccentColors[1];
        _state.DarkAccentColor = AccentColors.Contains(_state.DarkAccentColor, StringComparer.OrdinalIgnoreCase)
            ? _state.DarkAccentColor
            : AccentColors[0];
        _state.LightContrast = Math.Clamp(_state.LightContrast, 0, 100);
        _state.DarkContrast = Math.Clamp(_state.DarkContrast, 0, 100);
        _state.DiffMarkerMode = _state.DiffMarkerMode == "markers" ? "markers" : "color";
        _state.TerminalShell = TerminalShells.Contains(_state.TerminalShell) ? _state.TerminalShell : TerminalShells[0];
        _state.TerminalPosition = _state.TerminalPosition == "right" ? "right" : "bottom";
        _state.TerminalPanelSize = _state.TerminalPanelSize is >= 180 and <= 600 ? _state.TerminalPanelSize : 0;
        _state.TerminalPanelOpen = false;
        _state.ContentCodeFontSize = Math.Clamp(_state.ContentCodeFontSize, 9, 20);
        _state.UiFontIndex = Math.Clamp(_state.UiFontIndex, 0, 1);
        _state.ContentFontIndex = Math.Clamp(_state.ContentFontIndex, 0, 2);
        _state.CodeFontIndex = Math.Clamp(_state.CodeFontIndex, 0, 2);
        _state.UiFontWeightIndex = Math.Clamp(_state.UiFontWeightIndex, 0, 2);
        _state.ContentFontWeightIndex = Math.Clamp(_state.ContentFontWeightIndex, 0, 2);
        _state.CodeFontWeightIndex = Math.Clamp(_state.CodeFontWeightIndex, 0, 2);
        _state.Contrast = Math.Clamp(_state.Contrast, 0, 100);
        _state.ReduceMotion = _state.ReduceMotion is "on" or "off" ? _state.ReduceMotion : "system";
        _state.FollowUpMode = _state.FollowUpMode == "steer" ? "steer" : "queue";
        _state.ReviewMode = _state.ReviewMode is "quick" or "strict" ? _state.ReviewMode : "standard";
        _state.GitBranchPrefix = (_state.GitBranchPrefix ?? string.Empty).Trim();
        _state.ReviewInstructions ??= string.Empty;
        _state.WorktreeRoot ??= string.Empty;
        _state.AutoArchiveDays = _state.AutoArchiveDays > 0 ? Math.Clamp(_state.AutoArchiveDays, 7, 3650) : 0;
        // Codex renders conversation text at 14px; 15 came from an earlier calibration.
        _state.ContentFontSize = _state.ContentFontSize is 13 or 14 or 15 ? 14 : _state.ContentFontSize;
        _state.ContentFontSize = _state.ContentFontSize is >= 13 and <= 16 ? _state.ContentFontSize : 14;
        _state.InteractionMode = string.Equals(_state.InteractionMode, "chat", StringComparison.OrdinalIgnoreCase)
            ? "chat"
            : "work";
        _state.PinnedSort = string.Equals(_state.PinnedSort, "recent", StringComparison.OrdinalIgnoreCase)
            ? "recent"
            : "manual";
        _state.NotificationFilter = _state.NotificationFilter is "priority" or "pinned" or "automations"
            ? _state.NotificationFilter
            : "priority";
        _notificationFilter = _state.NotificationFilter;
        _state.Workspaces ??= [];
        _state.Automations ??= [];
        _state.ModelReasoningEfforts ??= [];

        // Sidebar width: match Codex's 238-468 range and migrate the old 284 default.
        if (Math.Abs(_state.SidebarWidth - 284) < 0.5 || _state.SidebarWidth < 238)
        {
            _state.SidebarWidth = 238;
        }

        _state.SidebarWidth = Math.Clamp(_state.SidebarWidth, 238, 468);

        foreach (var workspace in _state.Workspaces)
        {
            workspace.Id = string.IsNullOrWhiteSpace(workspace.Id) ? Guid.NewGuid().ToString("N") : workspace.Id;
            workspace.Path = workspace.Path?.Trim() ?? string.Empty;
            workspace.Name = string.IsNullOrWhiteSpace(workspace.Name)
                ? WorkspaceNameFromPath(workspace.Path)
                : workspace.Name;
            workspace.Sessions ??= [];
            // Messages live in KL Core; a gui-state session may legitimately have
            // none yet (fresh session, or one that was never opened in this client).
            // Dropping rows here used to lose pinned/archived flags on every restart.
            foreach (var session in workspace.Sessions)
            {
                session.Id = string.IsNullOrWhiteSpace(session.Id) ? Guid.NewGuid().ToString("N") : session.Id;
                session.Title = string.IsNullOrWhiteSpace(session.Title) ? Loc.T("新会话") : session.Title;
                session.Messages ??= [];
                if (session.IsPinned)
                {
                    pinnedOrderSeed++;
                    if (session.PinnedOrder == 0)
                    {
                        session.PinnedOrder = pinnedOrderSeed;
                    }
                    else
                    {
                        pinnedOrderSeed = Math.Max(pinnedOrderSeed, session.PinnedOrder);
                    }
                }
            }
        }

        if (_state.Workspaces.Count == 0)
        {
            var workspacePath = Environment.GetEnvironmentVariable("KL_GUI_WORKSPACE");
            if (string.IsNullOrWhiteSpace(workspacePath) && Directory.Exists(@"D:\kl"))
            {
                workspacePath = @"D:\kl";
            }
            workspacePath = string.IsNullOrWhiteSpace(workspacePath)
                ? Environment.CurrentDirectory
                : Path.GetFullPath(workspacePath);
            _state.Workspaces.Add(new WorkspaceState
            {
                Name = Path.GetFileName(workspacePath.TrimEnd(Path.DirectorySeparatorChar)) ?? Loc.T("工作区"),
                Path = workspacePath
            });
        }

        _state.ActiveWorkspaceId = _state.Workspaces.Any(workspace => workspace.Id == _state.ActiveWorkspaceId)
            ? _state.ActiveWorkspaceId
            : _state.Workspaces[0].Id;

        var now = DateTimeOffset.Now;
        foreach (var automation in _state.Automations)
        {
            automation.Id = string.IsNullOrWhiteSpace(automation.Id)
                ? Guid.NewGuid().ToString("N")
                : automation.Id;
            automation.Name = string.IsNullOrWhiteSpace(automation.Name) ? Loc.T("未命名自动化") : automation.Name.Trim();
            automation.Prompt ??= string.Empty;
            automation.LastResult ??= string.Empty;
            automation.LastStatus = automation.LastStatus switch
            {
                "running" or "运行中…" => "running", // i18n-keep
                "completed" or "完成" => "completed", // i18n-keep
                "failed" or "失败" => "failed", // i18n-keep
                _ => string.Empty
            };
            automation.IntervalMinutes = automation.IntervalMinutes < 15 ? 60 : automation.IntervalMinutes;
            if (automation.IsEnabled && (automation.NextRunAt is null || automation.NextRunAt <= now))
            {
                automation.NextRunAt = now.AddMinutes(automation.IntervalMinutes);
            }
            if (!automation.IsEnabled)
            {
                automation.NextRunAt = null;
            }
        }
    }

    private void BuildWorkspaceItems()
    {
        Workspaces.Clear();
        foreach (var workspaceState in _state.Workspaces)
        {
            Workspaces.Add(new WorkspaceItemViewModel(workspaceState) { IsExpanded = IsWorkMode });
        }

        RefreshWorkspacePathLabels();
    }

    /// <summary>
    /// Same-named projects get a dim path suffix; unique names stay clean.
    /// </summary>
    private void RefreshWorkspacePathLabels()
    {
        var duplicated = Workspaces
            .GroupBy(workspace => workspace.Name, StringComparer.OrdinalIgnoreCase)
            .Where(group => group.Count() > 1)
            .SelectMany(group => group)
            .ToHashSet();
        foreach (var workspace in Workspaces)
        {
            workspace.SetPathLabel(duplicated.Contains(workspace) ? workspace.Path : string.Empty);
        }
    }

    private void SelectSession(WorkspaceItemViewModel workspace, SessionState session)
    {
        _isCodeReviewDraftActive = false;
        UpdatePinnedRailActiveState();
        foreach (var item in Workspaces.SelectMany(candidate => candidate.Sessions))
        {
            item.IsSelected = false;
        }

        if (_activeWorkspace.Id != workspace.Id)
        {
            _activeWorkspace.IsSelected = false;
            _activeWorkspace = workspace;
            _activeWorkspace.IsSelected = true;
        }
        _activeWorkspace.IsExpanded = IsWorkMode;
        _activeSession = session;
        _activeSessionItem = workspace.Sessions.First(item => item.Id == session.Id);
        _activeSessionItem.IsSelected = true;
        if (_activeSessionItem.IsUnread)
        {
            _activeSessionItem.IsUnread = false;
            SaveState(silent: true);
        }
        _state.ActiveWorkspaceId = workspace.Id;
        _state.ActiveSessionId = session.Id;
        SessionTitle = session.Title;
        Composer = string.Empty;
        ClearAttachments();
        LoadMessages(session);
        OnPropertyChanged(nameof(WorkspaceName));
        OnPropertyChanged(nameof(EmptyStateTitle));
        OnPropertyChanged(nameof(WorkspacePath));
        OnPropertyChanged(nameof(CanRunReview));
        OnPropertyChanged(nameof(HeaderTitle));
        OnPropertyChanged(nameof(HasSessions));
        OnPropertyChanged(nameof(ShowNoSessions));
        OnPropertyChanged(nameof(UsageText));
        OnPropertyChanged(nameof(HasUsageText));
    }

    private void StartDraftSession()
    {
        _isCodeReviewDraftActive = false;
        UpdatePinnedRailActiveState();
        foreach (var item in Workspaces.SelectMany(candidate => candidate.Sessions))
        {
            item.IsSelected = false;
        }
        _activeSessionItem = null;
        ResetComposerModel();
        _activeSession = new SessionState
        {
            Title = Loc.T("新会话"),
            CreatedAt = DateTimeOffset.Now,
            UpdatedAt = DateTimeOffset.Now
        };
        _state.ActiveWorkspaceId = _activeWorkspace.Id;
        _state.ActiveSessionId = null;
        SessionTitle = Loc.T("新会话");
        Messages.Clear();
        Composer = string.Empty;
        ClearAttachments();
        OnPropertyChanged(nameof(WorkspaceName));
        OnPropertyChanged(nameof(EmptyStateTitle));
        OnPropertyChanged(nameof(WorkspacePath));
        OnPropertyChanged(nameof(CanRunReview));
        OnPropertyChanged(nameof(HeaderTitle));
        OnPropertyChanged(nameof(UsageText));
        OnPropertyChanged(nameof(HasUsageText));
    }

    private void EnsureSessionPersisted()
    {
        if (_activeSession is null)
        {
            StartDraftSession();
        }
        if (_activeWorkspace.State.Sessions.Contains(_activeSession!))
        {
            return;
        }

        _activeWorkspace.State.Sessions.Add(_activeSession!);
        var item = new SessionItemViewModel(_activeWorkspace, _activeSession!);
        _activeWorkspace.Sessions.Insert(0, item);
        _activeSessionItem = item;
        _state.ActiveSessionId = _activeSession!.Id;
        item.IsSelected = true;
        OnPropertyChanged(nameof(HasSessions));
        OnPropertyChanged(nameof(ShowNoSessions));
        OnPropertyChanged(nameof(SavedSessionCount));
    }

    private void LoadMessages(SessionState session)
    {
        Messages.Clear();
        foreach (var message in session.Messages)
        {
            var item = ChatItemViewModel.FromStored(message, session.UpdatedAt);
            if (item.IsUser)
            {
                ApplyTurnLabelRule(item);
            }
            Messages.Add(item);
        }
 
        GroupToolMessages();
    }
 
    private void ApplyTurnLabelRule(ChatItemViewModel userItem)
    {
        var previous = Messages.LastOrDefault(item => item.IsUser && !ReferenceEquals(item, userItem));
        userItem.ShowTurnLabel = ChatItemViewModel.IsNewTurnDay(previous, userItem);
    }

    /// <summary>
    /// Codex groups only repeated calls: a single tool call renders on its own row,
    /// two or more consecutive calls of the same kind collapse into a 运行了命令 group.
    /// </summary>
    private void AddToolItem(ChatItemViewModel tool)
    {
        var kind = tool.EffectiveKindLabel();
        if (Messages.Count > 0
            && Messages[^1] is { IsToolGroup: true } group
            && string.Equals(group.GroupKind, kind, StringComparison.Ordinal))
        {
            group.AddChild(tool);
            return;
        }

        if (Messages.Count > 0
            && Messages[^1] is { IsTool: true } previous
            && !previous.IsToolGroup
            && string.Equals(previous.EffectiveKindLabel(), kind, StringComparison.Ordinal))
        {
            var promoted = ChatItemViewModel.ToolGroup(kind);
            promoted.AddChild(previous);
            promoted.AddChild(tool);
            Messages[^1] = promoted;
            return;
        }

        Messages.Add(tool);
    }

    private void GroupToolMessages()
    {
        if (Messages.Count == 0)
        {
            return;
        }

        var flat = Messages.ToList();
        Messages.Clear();
        var buffer = new List<ChatItemViewModel>();
        foreach (var item in flat)
        {
            if (item.IsTool)
            {
                if (buffer.Count > 0 && !string.Equals(buffer[0].EffectiveKindLabel(), item.EffectiveKindLabel(), StringComparison.Ordinal))
                {
                    FlushToolBuffer(buffer);
                }

                buffer.Add(item);
            }
            else
            {
                FlushToolBuffer(buffer);
                Messages.Add(item);
            }
        }

        FlushToolBuffer(buffer);
    }

    private void FlushToolBuffer(List<ChatItemViewModel> buffer)
    {
        if (buffer.Count == 0)
        {
            return;
        }

        if (buffer.Count == 1)
        {
            Messages.Add(buffer[0]);
        }
        else
        {
            var group = ChatItemViewModel.ToolGroup(buffer[0].EffectiveKindLabel());
            foreach (var item in buffer)
            {
                group.AddChild(item);
            }

            Messages.Add(group);
        }

        buffer.Clear();
    }

    /// <summary>Keeps the session's in-memory transcript so switching back is instant; never saved.</summary>
    private void SyncSessionMessages()
    {
        if (_activeSession is null)
        {
            return;
        }
        _activeSession.Messages = Messages
            .SelectMany(item => (IEnumerable<ChatItemViewModel>)(item.IsToolGroup ? item.Children : new[] { item }))
            .Select(item => item.ToStored())
            .ToList();
    }

    private void UpdateSessionOrder()
    {
        if (_activeSession is null || _activeSessionItem is null)
        {
            return;
        }
        _activeSessionItem.Title = _activeSession.Title;
        _activeSessionItem.RefreshTitle();
        _activeSessionItem.RefreshTime();
        var ordered = _activeWorkspace.Sessions
            .OrderByDescending(item => item.State.UpdatedAt)
            .ToList();
        for (var index = 0; index < ordered.Count; index++)
        {
            var oldIndex = _activeWorkspace.Sessions.IndexOf(ordered[index]);
            if (oldIndex != index)
            {
                _activeWorkspace.Sessions.Move(oldIndex, index);
            }
        }
    }

    private ChatItemViewModel EnsureReasoningItem()
    {
        if (_activeReasoning is not null)
        {
            return _activeReasoning;
        }
        _activeReasoning = ChatItemViewModel.Reasoning();
        _activeReasoning.Start("running");
        Messages.Add(_activeReasoning);
        return _activeReasoning;
    }

    private ChatItemViewModel EnsureAssistantItem()
    {
        if (_activeAssistant is not null)
        {
            return _activeAssistant;
        }
        _activeAssistant = ChatItemViewModel.Assistant(string.Empty);
        _activeAssistant.Start("running");
        Messages.Add(_activeAssistant);
        return _activeAssistant;
    }

    private void AddError(string message)
    {
        ErrorMessage = message;
        Messages.Add(ChatItemViewModel.Error(message));
    }

    public void RefreshRecentSessions(HashSet<SessionItemViewModel>? matches = null)
    {
        var query = SearchText.Trim();
        var all = Workspaces
            .SelectMany(workspace => workspace.Sessions)
            .Where(item => matches is not null
                ? matches.Contains(item)
                : query.Length == 0 || item.Matches(query))
            .ToList();

        var pinned = all
            .Where(item => !item.IsArchived && item.IsPinned)
            .ToList();
        pinned = IsPinnedSortByRecent
            ? pinned
                .OrderByDescending(item => IsSessionSortByCreated ? item.State.CreatedAt : item.State.UpdatedAt)
                .ToList()
            : pinned
                .OrderBy(item => item.State.PinnedOrder == 0 ? int.MaxValue : item.State.PinnedOrder)
                .ThenByDescending(item => item.State.UpdatedAt)
                .ToList();
        pinned = pinned.Take(50).ToList();

        var items = all
            .Where(item => !item.IsArchived && !item.IsPinned)
            .OrderByDescending(item => IsSessionSortByCreated ? item.State.CreatedAt : item.State.UpdatedAt)
            .Take(100)
            .ToList();

        var archived = all
            .Where(item => item.IsArchived)
            .OrderByDescending(item => item.State.UpdatedAt)
            .Take(100)
            .ToList();

        // Rebuilding the observable collection on every save makes Avalonia's
        // item container generator re-render identical rows; only publish a
        // change when the visible sequence actually differs.
        SyncList(PinnedSessions, pinned);
        SyncList(RecentSessions, items);
        SyncList(ArchivedSessions, archived);

      OnPropertyChanged(nameof(HasPinnedSessions));  
      OnPropertyChanged(nameof(IsPinnedExpanded));  
        OnPropertyChanged(nameof(HasRecentSessions));
        OnPropertyChanged(nameof(ShowNoRecentSessions));
        OnPropertyChanged(nameof(ShowArchivedSessions));
    }

    private static void SyncList(ObservableCollection<SessionItemViewModel> target, List<SessionItemViewModel> items)
    {
        var unchanged = items.Count == target.Count;
        if (unchanged)
        {
            for (var index = 0; index < items.Count; index++)
            {
                if (!ReferenceEquals(items[index], target[index]))
                {
                    unchanged = false;
                    break;
                }
            }
        }

        if (unchanged)
        {
            return;
        }

        target.Clear();
        foreach (var item in items)
        {
            target.Add(item);
        }
    }

    public void ToggleSessionPinned(SessionItemViewModel session)
    {
        session.IsPinned = !session.IsPinned;
        if (session.IsPinned)
        {
            MovePinnedSession(session, int.MaxValue);
            return;
        }

        session.State.PinnedOrder = 0;
        SaveState();
    }

    /// <summary>Codex 手动排序: drop a pinned chat at a new position in the 置顶 list.</summary>
    public void MovePinnedSession(SessionItemViewModel session, int targetIndex)
    {
        var ordered = Workspaces
            .SelectMany(workspace => workspace.Sessions)
            .Where(item => item.IsPinned && item.State.PinnedOrder > 0)
            .OrderBy(item => item.State.PinnedOrder)
            .ToList();

        if (!ordered.Contains(session))
        {
            ordered.Add(session);
        }

        var currentIndex = ordered.FindIndex(item => ReferenceEquals(item, session));
        if (currentIndex >= 0)
        {
            ordered.RemoveAt(currentIndex);
        }

        var index = Math.Clamp(targetIndex, 0, ordered.Count);
        ordered.Insert(index, session);
        for (var i = 0; i < ordered.Count; i++)
        {
            ordered[i].State.PinnedOrder = i + 1;
        }

        RefreshRecentSessions();
        SaveState();
    }

    /// <summary>Drag a chat inside its project list (Codex project rows).</summary>
    public void MoveSessionWithinWorkspace(SessionItemViewModel session, int targetIndex)
    {
        var workspace = session.Workspace;
        var ordered = workspace.Sessions.ToList();
        var current = ordered.IndexOf(session);
        if (current < 0)
        {
            return;
        }

        ordered.RemoveAt(current);
        var index = Math.Clamp(targetIndex, 0, ordered.Count);
        ordered.Insert(index, session);
        for (var i = 0; i < ordered.Count; i++)
        {
            ordered[i].State.SortOrder = i + 1;
        }

        for (var i = 0; i < ordered.Count; i++)
        {
            var from = workspace.Sessions.IndexOf(ordered[i]);
            if (from != i)
            {
                workspace.Sessions.Move(from, i);
            }
        }

        workspace.State.Sessions = ordered.Select(item => item.State).ToList();
        SaveState();
    }

    /// <summary>Drag a project folder row to reorder the 项目 section.</summary>
    public void MoveWorkspace(WorkspaceItemViewModel workspace, int targetIndex)
    {
        var ordered = Workspaces.ToList();
        var current = ordered.IndexOf(workspace);
        if (current < 0)
        {
            return;
        }

        ordered.RemoveAt(current);
        var index = Math.Clamp(targetIndex, 0, ordered.Count);
        ordered.Insert(index, workspace);
        for (var i = 0; i < ordered.Count; i++)
        {
            var from = Workspaces.IndexOf(ordered[i]);
            if (from != i)
            {
                Workspaces.Move(from, i);
            }
        }

        _state.Workspaces = ordered.Select(item => item.State).ToList();
        SaveState();
    }

    /// <summary>Archives the chat currently on screen (Ctrl+Shift+A).</summary>
    public void ArchiveActiveSession()
    {
        if (_activeSessionItem is { } session)
        {
            ArchiveSession(session);
        }
    }

    /// <summary>Pins or unpins the chat currently on screen (Ctrl+Alt+P).</summary>
    public void ToggleActiveSessionPinned()
    {
        if (_activeSessionItem is { } session)
        {
            ToggleSessionPinned(session);
        }
    }

    public void MarkSessionUnread(SessionItemViewModel session)
    {
        session.IsUnread = true;
        SaveState();
    }

    /// <summary>Marks the chat currently on screen unread (Ctrl+Shift+U).</summary>
    public void ToggleActiveSessionUnread()
    {
        if (_activeSessionItem is { } session)
        {
            session.IsUnread = !session.IsUnread;
            SaveState();
        }
    }

    /// <summary>Last fenced code block in the newest assistant reply.</summary>
    public string? LastAssistantCodeBlock()
    {
        for (var index = Messages.Count - 1; index >= 0; index--)
        {
            if (Messages[index].IsAssistant
                && ExtractLastCodeBlock(Messages[index].Text) is { } code)
            {
                return code;
            }
        }

        return null;
    }

    public static string? ExtractLastCodeBlock(string markdown)
    {
        var blocks = new List<string>();
        var current = new System.Text.StringBuilder();
        var inside = false;
        foreach (var line in markdown.Replace("\r\n", "\n").Split('\n'))
        {
            if (line.TrimStart().StartsWith("```", StringComparison.Ordinal))
            {
                if (inside)
                {
                    blocks.Add(current.ToString().TrimEnd().Replace(Environment.NewLine, "\n"));
                    current.Clear();
                }

                inside = !inside;
                continue;
            }

            if (inside)
            {
                current.AppendLine(line);
            }
        }

        return blocks.Count == 0 ? null : blocks[^1];
    }

    public void ArchiveSession(SessionItemViewModel session)
    {
        session.IsArchived = true;
        SaveState();
        _ = PushArchivedAsync(session, archived: true);
    }

    public void UnarchiveSession(SessionItemViewModel session)
    {
        session.IsArchived = false;
        SaveState();
        _ = PushArchivedAsync(session, archived: false);
    }

    /// <summary>Mirrors the local archive flag into the session store.</summary>
    private async Task PushArchivedAsync(SessionItemViewModel session, bool archived)
    {
        try
        {
            await _core.ArchiveAsync(session.Id, archived, CancellationToken.None)
                .ConfigureAwait(false);
        }
        catch (Exception error) when (error is JsonRpcException or IOException or InvalidOperationException)
        {
            _dispatch(() =>
            {
                session.IsArchived = !archived;
                SaveState();
                SetCoreStatus(Loc.F("{0}失败：{1}", (archived ? Loc.T("归档") : Loc.T("取消归档")), (error.Message)));
            });
        }
    }
}
