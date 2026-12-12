using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Avalonia;
using Avalonia.Controls;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    private static readonly string[] SupportedPermissionModes = ["full", "auto", "ask"];
    private int _permissionModeVersion;
    private static readonly HashSet<string> SupportedAttachmentExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".txt", ".md", ".json", ".jsonl", ".cs", ".ts", ".tsx", ".js", ".jsx", ".css", ".html",
        ".xml", ".yaml", ".yml", ".ps1", ".py", ".java", ".go", ".rs", ".sql", ".toml", ".ini",
        ".log", ".csv", ".csproj", ".props", ".targets", ".sln"
    };
    private const int MaxAttachmentCount = 8;
    private const int MaxAttachmentCharacters = 100_000;
    private readonly string _homeDirectory;
    private string _agentsPath;
    private readonly StateStore _stateStore;
    private readonly ProviderCacheStore _providerCacheStore;
    /// <summary>An imported state file must survive until restart instead of being overwritten by autosave.</summary>
    private bool _stateImported;
    private readonly IPluginCatalogService _pluginCatalogService;
    private AppState _state;
    private WorkspaceItemViewModel _activeWorkspace;
    private SessionState? _activeSession;
    private SessionItemViewModel? _activeSessionItem;
    private SessionItemViewModel? _dialogTarget;
    private WorkspaceItemViewModel? _renameWorkspaceTarget;
    private ChatItemViewModel? _activeReasoning;
    private ChatItemViewModel? _activeAssistant;
    private string _composer = string.Empty;
    private string _searchText = string.Empty;
    private string _sessionTitle = Loc.T("新会话");
    private string _settingsPermissionMode = "full";
    private int _settingsContentFontSize = 14;
    private string _settingsStatus = string.Empty;
    private string _settingsSelectedModel = string.Empty;
    private string _libraryDraftTitle = string.Empty;
    private string _doctorSummary = string.Empty;
    private bool _isDoctorRunning;
    private string _libraryDraftContent = string.Empty;
    private string _settingsApiKeyDraft = string.Empty;
    private string _renameTitle = string.Empty;
    private string _deletePrompt = string.Empty;
    private bool _isBusy;
    private bool _isSidebarVisible = true;
    private bool _isSearchVisible;
    private bool _isRecentExpanded = true;
    private bool _isChatPage = true;
    private bool _isLibraryPage;
    private bool _isCodeReviewDraftActive;
    private bool _isPluginsPage;
    private bool _isAutomationPage;
    private bool _isProjectsPage;
    private bool _isSettingsPage;
    private bool _isRenameDialogOpen;
    private bool _isDeleteDialogOpen;
    private bool _isTestingConnection;
    private bool _settingsStatusIsError;
    private string _errorMessage = string.Empty;
    private readonly ImportDiscoveryService _importService;
    private bool _isImportScanning;
    private string _importStatusText = Loc.T("点击“扫描”查找 Codex 或 Claude 的说明文件与用户技能。");
    private string _pluginStatus = string.Empty;
    private string _pluginSearch = string.Empty;
    private IReadOnlyList<PluginItemViewModel> _allPlugins = [];
    private AutomationItemViewModel? _automationDialogTarget;
    private AutomationItemViewModel? _automationDeleteTarget;
    private AutomationIntervalOption? _selectedAutomationInterval;
    private string _automationPrompt = string.Empty;
    private string _automationName = string.Empty;
    private string _automationRepeat = "daily";
    private string _automationTimeOfDay = "09:00";
    private string _automationNotify = "important";
    private bool _automationRunLocal = true;
    private bool _automationNewChat;
    private string _automationModel = string.Empty;
    private bool _isAutomationAdvancedOpen;
    private string _automationDialogStatus = string.Empty;
    private string _automationDeletePrompt = string.Empty;
    private bool _isAutomationDialogOpen;
    private bool _isAutomationDeleteDialogOpen;
    private bool _automationSchedulerBusy;
    private bool _isSettingsOpen;
    private SettingsPane _settingsPane = SettingsPane.General;
    private AutomationFilter _automationFilter = AutomationFilter.All;
    private string _automationSearch = string.Empty;

    public MainWindowViewModel(
        StateStore? stateStore = null,
        IPluginCatalogService? pluginCatalogService = null,
        ICoreSessionService? coreSessionService = null,
        Action<Action>? dispatcher = null,
        string? homeDirectory = null,
        ProviderCacheStore? providerCacheStore = null,
        ImportDiscoveryService? importService = null)
    {
        _homeDirectory = homeDirectory ?? KlDataPaths.Default.HomeDirectory;
        _importService = importService ?? new ImportDiscoveryService(klHome: _homeDirectory);
        _agentsPath = Path.Combine(_homeDirectory, "AGENTS.md");
        _stateStore = stateStore ?? new StateStore();
        _providerCacheStore = providerCacheStore
            ?? new ProviderCacheStore(Path.Combine(
                Path.GetDirectoryName(_stateStore.Path) ?? _homeDirectory,
                "providers-cache.json"));
        _pluginCatalogService = pluginCatalogService ?? new LocalPluginCatalogService();
        _core = coreSessionService ?? new UnavailableCoreSessionService();
        _dispatch = dispatcher ?? (static action => action());
        _core.EventReceived += OnCoreEventReceived;
        _state = _stateStore.Load();
        NormalizeState();
        HydrateProviderCache();
        BuildShortcutRows();
        LoadRemoteCoreSettings();
        RefreshPinnedRailItems();
        BuildWorkspaceItems();
        Workspaces.CollectionChanged += (_, _) =>
        {
            if (IsProjectsPage)
            {
                RebuildProjectRows();
            }
        };
        _activeWorkspace = Workspaces.First(workspace => workspace.Id == _state.ActiveWorkspaceId);
        _activeWorkspace.IsSelected = true;
        StartDraftSession();

        RightPanelTabs.CollectionChanged += (_, _) =>
        {
            OnPropertyChanged(nameof(HasTabs));
            OnPropertyChanged(nameof(HasTerminalTabs));
        };
        MemoryEntries.CollectionChanged += (_, _) => OnPropertyChanged(nameof(ShowMemoryEntries));
        UsageRows.CollectionChanged += (_, _) => OnPropertyChanged(nameof(ShowUsageRows));
        McpTools.CollectionChanged += (_, _) => OnPropertyChanged(nameof(ShowMcpTools));
        RefreshSettingsDraft();
        RefreshPlugins();
        BuildAutomationItems();
        foreach (var item in _state.LibraryItems)
        {
            LibraryItems.Add(new LibraryItemViewModel(item));
        }
        RefreshHomeSuggestions();

        SaveState(silent: true);

        Messages.CollectionChanged += (_, _) =>
        {
            OnPropertyChanged(nameof(IsEmpty));
            OnPropertyChanged(nameof(ShowHistorySkeleton));
            OnPropertyChanged(nameof(ShowHomePanel));
            OnPropertyChanged(nameof(HasConversation));
            OnPropertyChanged(nameof(ShowConversationHeader));
            OnPropertyChanged(nameof(ShowWorkspaceStrip));
            OnPropertyChanged(nameof(ShowChatComposerChips));
            OnPropertyChanged(nameof(ComposerMargin));
            OnPropertyChanged(nameof(ComposerMaxWidth));
            OnPropertyChanged(nameof(ComposerPlaceholder));
            RefreshLatestAssistant();
        };

        _ = InitializeCoreAsync();
    }

    private void RefreshLatestAssistant()
    {
        var latest = Messages.LastOrDefault(item => item.IsAssistant);
        foreach (var item in Messages)
        {
            item.SetLatestAssistant(ReferenceEquals(item, latest));
        }
    }

    public ObservableCollection<WorkspaceItemViewModel> Workspaces { get; } = [];
    public ObservableCollection<ChatItemViewModel> Messages { get; } = [];
    public ObservableCollection<AttachmentItemViewModel> PendingAttachments { get; } = [];
    public ObservableCollection<PluginItemViewModel> Plugins { get; } = [];
    public ObservableCollection<ImportCandidateRow> ImportCandidates { get; } = [];
    public ObservableCollection<SessionItemViewModel> RecentSessions { get; } = [];
    public ObservableCollection<SessionItemViewModel> PinnedSessions { get; } = [];
    public ObservableCollection<SessionItemViewModel> ArchivedSessions { get; } = [];
    public ObservableCollection<PinnedRailItemViewModel> PinnedRailItems { get; } = [];
    public ObservableCollection<AutomationItemViewModel> Automations { get; } = [];
    public ObservableCollection<LibraryItemViewModel> LibraryItems { get; } = [];
    public ObservableCollection<LibraryItemViewModel> HomeSuggestions { get; } = [];
    public bool HasHomeSuggestions => HomeSuggestions.Count > 0;
    public IReadOnlyList<AutomationIntervalOption> AutomationIntervals { get; } =
    [
        new(15, Loc.T("每 15 分钟")),
        new(60, Loc.T("每小时")),
        new(360, Loc.T("每 6 小时")),
        new(1440, Loc.T("每天"))
    ];
    public IReadOnlyList<ReasoningEffortOption> ReasoningEffortOptions { get; } =
    [
        new("default", "default"),
        new("low", "low"),
        new("medium", "medium"),
        new("high", "high")
    ];


    public string UserInitials
    {
        get
        {
            var name = Environment.UserName;
            var letters = new string(name.Where(char.IsLetter).ToArray());
            if (letters.Length >= 2)
            {
                return letters[..2].ToLowerInvariant();
            }

            return letters.Length == 1 ? letters.ToLowerInvariant() : "kl";
        }
    }

    public string UserDisplayName
    {
        get
        {
            var name = Environment.UserName;
            return string.IsNullOrWhiteSpace(name) ? Loc.T("本地用户") : name;
        }
    }

    public string ComposerPlaceholder => HasQueuedTurns
        ? Loc.F("已排队 {0} 条；回复完成后自动发送", (QueuedTurnCount))
        : HasConversation
            ? IsChatMode ? Loc.T("和 kl 一起聊天") : Loc.T("和 kl 一起工作")
            : IsChatMode ? Loc.T("使用 Chat") : Loc.T("随心输入");

    /// <summary>Codex-style empty-state headline that follows the selected mode.</summary>
    public string EmptyStateTitle => IsChatMode ? Loc.T("我们要做什么?") : Loc.F("我们应该在{0}中做些什么?", (WorkspaceName));
    public bool IsSettingsOpen
    {
        get => _isSettingsOpen;
        private set
        {
            if (SetProperty(ref _isSettingsOpen, value))
            {
                // Settings renders as a page over the body, so the rail and
                // section title follow the same flag.
                _isSettingsPage = value;
                OnPropertyChanged(nameof(IsSettingsPage));
                OnPropertyChanged(nameof(ShowChatPanelToggle));
                OnPropertyChanged(nameof(ShowHomeSidebar));
                        OnPropertyChanged(nameof(ShowPluginsSidebar));
                        OnPropertyChanged(nameof(ShowAutomationSidebar));
                        OnPropertyChanged(nameof(HasSecondSidebar));
            }
        }
    }
    public SettingsPane ActiveSettingsPane => _settingsPane;
    public bool IsSettingsGeneral => _settingsPane == SettingsPane.General;
    public bool IsSettingsNotifications => _settingsPane == SettingsPane.Notifications;
    public bool IsSettingsAppearance => _settingsPane == SettingsPane.Appearance;
    public bool IsSettingsMemory => _settingsPane == SettingsPane.Memory;
    public bool IsSettingsArchived => _settingsPane == SettingsPane.Archived;
    public bool IsSettingsShortcuts => _settingsPane == SettingsPane.Shortcuts;
    public bool IsSettingsProviders => _settingsPane == SettingsPane.Providers;
    public bool IsSettingsModels => _settingsPane == SettingsPane.Models;
    public bool IsSettingsUsage => _settingsPane == SettingsPane.Usage;
    public bool IsSettingsConfig => _settingsPane == SettingsPane.Config;
    public WorkspaceItemViewModel ActiveWorkspace => _activeWorkspace;

    public bool IsSettingsImport => _settingsPane == SettingsPane.Import;
    public bool IsSettingsCloudPc => _settingsPane == SettingsPane.CloudPc;
    public bool IsSettingsCodeReview => _settingsPane == SettingsPane.CodeReview;
    public bool IsSettingsStorage => _settingsPane == SettingsPane.Storage;
    public bool IsSettingsPersonalization => _settingsPane == SettingsPane.Personalization;
    public bool IsSettingsPlugins => _settingsPane == SettingsPane.Plugins;
    public bool IsSettingsPasswords => _settingsPane == SettingsPane.Passwords;
    public bool IsSettingsHooks => _settingsPane == SettingsPane.Hooks;
    public bool IsSettingsConnections => _settingsPane == SettingsPane.Connections;
    public bool IsSettingsGit => _settingsPane == SettingsPane.Git;
    public bool IsSettingsEnvironments => _settingsPane == SettingsPane.Environments;
    public bool IsSettingsWorktrees => _settingsPane == SettingsPane.Worktrees;
    public bool IsSettingsAudit => _settingsPane == SettingsPane.Audit;
    public string SettingsPaneTitle => _settingsPane switch
    {
        SettingsPane.Notifications => Loc.T("通知"),
        SettingsPane.Import => Loc.T("导入"),
        SettingsPane.Appearance => Loc.T("外观"),
        SettingsPane.Archived => Loc.T("已归档的聊天"),
        SettingsPane.Storage => Loc.T("存储空间"),
        SettingsPane.Config => Loc.T("配置"),
        SettingsPane.Personalization => Loc.T("个性化"),
        SettingsPane.Shortcuts => Loc.T("键盘快捷键"),
        SettingsPane.Providers => Loc.T("模型提供商"),
        SettingsPane.Usage => Loc.T("使用情况和计费"),
        SettingsPane.Plugins => Loc.T("插件"),
        SettingsPane.Passwords => Loc.T("密码"),
        SettingsPane.CloudPc => Loc.T("云电脑"),
        SettingsPane.Hooks => Loc.T("钩子"),
        SettingsPane.Connections => Loc.T("连接"),
        SettingsPane.CodeReview => Loc.T("代码审查"),
        SettingsPane.Git => "Git",
        SettingsPane.Environments => Loc.T("环境"),
        SettingsPane.Worktrees => "Worktrees",
        SettingsPane.Memory => Loc.T("记忆"),
        SettingsPane.Models => Loc.T("模型与连接"),
        SettingsPane.Audit => Loc.T("审计日志"),
        _ => Loc.T("常规")
    };
    public string SettingsPaneSubtitle => _settingsPane switch
    {
        SettingsPane.Import => Loc.T("将其他 AI 应用的设置、项目和聊天导入 KL"),
        SettingsPane.Config => Loc.T("配置新聊天的权限、网页访问和智能体回复"),
        SettingsPane.Plugins => Loc.T("管理插件、技能和 MCP"),
        SettingsPane.CloudPc => Loc.T("管理云端浏览设置和已保存的网站 Cookie"),
        SettingsPane.Hooks => Loc.T("通过配置和已启用的插件管理生命周期钩子。"),
        SettingsPane.Environments => Loc.T("本地环境用于指导 KL 如何为项目设置工作树。"),
        SettingsPane.Memory => Loc.T("用户记忆对所有项目生效；工作区记忆只属于当前项目。"),
        SettingsPane.Providers => Loc.T("连接你使用的模型提供商；请求地址、协议和密钥由 KL Core 管理。"),
        SettingsPane.Models => Loc.T("KL Core 执行所有模型调用；这里只保存默认选择和凭据。"),
        SettingsPane.Audit => Loc.T("KL Core 记录的最近工具调用与审批决策。"),
        _ => string.Empty
    };

    public bool HasSettingsPaneSubtitle => SettingsPaneSubtitle.Length > 0;

    public bool IsAutomationFilterAll => _automationFilter == AutomationFilter.All;
    public bool IsAutomationFilterActive => _automationFilter == AutomationFilter.Active;
    public bool IsAutomationFilterEnded => _automationFilter == AutomationFilter.Ended;
    public string AutomationEmptyTitle => Automations.Count == 0 ? Loc.T("还没有自动化任务") : Loc.T("没有匹配的自动化任务");
    public string AutomationEmptyDescription => Automations.Count == 0
        ? Loc.T("创建任务后可手动运行；启用后会按间隔自动执行。")
        : Loc.T("调整筛选条件或搜索关键词后再试。");
    public bool IsRenameDialogOpen
    {
        get => _isRenameDialogOpen;
        private set
        {
            if (SetProperty(ref _isRenameDialogOpen, value))
            {
                OnPropertyChanged(nameof(IsModalDialogOpen));
            }
        }
    }
    public bool IsDeleteDialogOpen
    {
        get => _isDeleteDialogOpen;
        private set
        {
            if (SetProperty(ref _isDeleteDialogOpen, value))
            {
                OnPropertyChanged(nameof(IsModalDialogOpen));
            }
        }
    }

    /// <summary>Any modal dialog owns the keyboard; the terminal must not eat its keys.</summary>
    public bool IsModalDialogOpen => IsRenameDialogOpen || IsDeleteDialogOpen || IsCloseConfirmOpen
        || IsCreateProjectDialogOpen || IsAutomationDialogOpen || IsAutomationDeleteDialogOpen || IsLibraryNoteDialogOpen
        || IsWorktreeDeleteConfirmOpen;

    private bool _isCloseConfirmOpen;
    public bool IsCloseConfirmOpen
    {
        get => _isCloseConfirmOpen;
        private set
        {
            if (SetProperty(ref _isCloseConfirmOpen, value))
            {
                OnPropertyChanged(nameof(IsModalDialogOpen));
            }
        }
    }

    public void OpenCloseConfirm() => IsCloseConfirmOpen = true;

    public void CloseCloseConfirm() => IsCloseConfirmOpen = false;

    /// <summary>Localized chip label for the stored approval mode code.</summary>
    public string PermissionModeLabel => Loc.T(_state.PermissionMode switch
    {
        "auto" => Loc.T("帮我批准"),
        "ask" => Loc.T("请求批准"),
        _ => Loc.T("完全访问")
    });
    public int ContentFontSize => _state.ContentFontSize;

    /// <summary>Raised for a finished turn or a pending approval; the window decides about focus.</summary>
    public event Action<AttentionKind, bool>? AttentionRequested;

    internal void RequestAttention(AttentionKind kind) =>
        AttentionRequested?.Invoke(kind, _state.NotificationSound);

    public bool SettingsFullAccess
    {
        get => IsPermissionFull;
        set
        {
            if (value == IsPermissionFull)
            {
                return;
            }

            SetPermissionMode(value ? "full" : "auto");
            OnPropertyChanged();
        }
    }

    public string RemoteTokenStatusText { get; private set; } = Loc.T("未保存");

    /// <summary>Re-reads which credential files exist for the 密码 pane.</summary>
    public void RefreshCredentials()
    {
        RemoteTokenStatusText = File.Exists(RemoteTokenPath) ? Loc.T("已保存") : Loc.T("未保存");
        OnPropertyChanged(nameof(RemoteTokenStatusText));
    }

    public string TurnNotificationMode => _state.TurnNotifications;

    public int TurnNotificationIndex
    {
        get => _state.TurnNotifications switch
        {
            "always" => 1,
            "never" => 2,
            _ => 0
        };
        set
        {
            var mode = value switch
            {
                1 => "always",
                2 => "never",
                _ => "unfocused"
            };
            if (_state.TurnNotifications == mode)
            {
                return;
            }

            _state.TurnNotifications = mode;
            SaveState();
            OnPropertyChanged();
            OnPropertyChanged(nameof(TurnNotificationMode));
        }
    }

    public string Composer
    {
        get => _composer;
        set
        {
            if (SetProperty(ref _composer, value))
            {
                OnPropertyChanged(nameof(CanSend));
                OnPropertyChanged(nameof(CanQueueSend));
            }
        }
    }

    public string SearchText
    {
        get => _searchText;
        set
        {
            if (SetProperty(ref _searchText, value))
            {
                ApplySearch();
            }
        }
    }

    /// <summary>Ctrl+K query; independent from the sidebar search.</summary>
    public string PaletteQuery
    {
        get => _paletteQuery;
        set
        {
            if (!SetProperty(ref _paletteQuery, value))
            {
                return;
            }

            OnPropertyChanged(nameof(ShowPaletteActions));
            if (IsSearchPaletteOpen)
            {
                RefreshPaletteSessions();
                RefreshPaletteFileSearch();
            }
        }
    }

    private ChatItemViewModel? _editingUserItem;
    private string? _rewindModelText;
    private ChatItemViewModel? _pendingUserItem;
    private bool _suppressRewindReload;

    public bool IsEditingUserMessage => _editingUserItem is not null;

    public string EditMessageBanner =>
        Loc.T("正在编辑消息：发送后会替换这条消息及其后的回复。工具的改动不会被撤销。");

    private void RaiseEditState()
    {
        OnPropertyChanged(nameof(IsEditingUserMessage));
        OnPropertyChanged(nameof(EditMessageBanner));
    }

    public void CancelEditUserMessage()
    {
        if (_editingUserItem is null)
        {
            return;
        }
        _editingUserItem = null;
        _rewindModelText = null;
        RaiseEditState();
    }

    public bool IsBusy
    {
        get => _isBusy;
        private set
        {
            if (SetProperty(ref _isBusy, value))
            {
                OnPropertyChanged(nameof(CanSend));
                OnPropertyChanged(nameof(CanQueueSend));
            }
        }
    }

    public bool CanSend => (!IsBusy || IsFollowUpQueue)
        && !IsCoreReadOnly
        && !IsCoreRetrying
        && (!string.IsNullOrWhiteSpace(Composer) || HasPendingAttachments);
    public bool CanQueueSend => IsBusy
        && IsFollowUpQueue
        && !IsCoreReadOnly
        && !IsCoreRetrying
        && (!string.IsNullOrWhiteSpace(Composer) || HasPendingAttachments);
    public bool HasPendingAttachments => PendingAttachments.Count > 0;
    public string ErrorMessage
    {
        get => _errorMessage;
        private set
        {
            if (SetProperty(ref _errorMessage, value))
            {
                OnPropertyChanged(nameof(HasError));
            }
        }
    }

    public string SettingsPermissionMode
    {
        get => _settingsPermissionMode;
        set => SetProperty(ref _settingsPermissionMode, value);
    }

    public int SettingsContentFontSize
    {
        get => _settingsContentFontSize;
        set => SetProperty(ref _settingsContentFontSize, value);
    }

    public string SettingsStatus
    {
        get => _settingsStatus;
        private set
        {
            if (SetProperty(ref _settingsStatus, value))
            {
                OnPropertyChanged(nameof(HasSettingsStatus));
            }
        }
    }

    public string RenameTitle
    {
        get => _renameTitle;
        set => SetProperty(ref _renameTitle, value);
    }

    public string DeletePrompt
    {
        get => _deletePrompt;
        private set => SetProperty(ref _deletePrompt, value);
    }

    public string RenameDialogTitle => _renameWorkspaceTarget is null ? Loc.T("重命名会话") : Loc.T("编辑项目");

    public bool IsEditingWorkspace => _renameWorkspaceTarget is not null;
    public string RenameSourcePath => _renameWorkspaceTarget?.Path ?? string.Empty;
    public string RenameSourceParentPath => _renameWorkspaceTarget?.ParentPath ?? string.Empty;

    public void RemoveWorkspaceFromDialog()
    {
        if (_renameWorkspaceTarget is not { } workspace)
        {
            return;
        }

        CloseDialogs();
        RemoveWorkspace(workspace);
    }

    public void SetWorkspaceSourcePath(string path)
    {
        if (_renameWorkspaceTarget is not { } workspace || string.IsNullOrWhiteSpace(path))
        {
            return;
        }

        workspace.State.Path = path;
        RefreshWorkspacePathLabels();
        OnPropertyChanged(nameof(RenameSourcePath));
        OnPropertyChanged(nameof(RenameSourceParentPath));
        SaveState();
    }

    public void Navigate(AppSection section)
    {
        if (section == AppSection.Settings)
        {
            OpenSettings();
            return;
        }

        // Re-clicking the section already on screen would replay the page fade
        // and reset list state; keep it still.
        var sameSection = !IsSettingsOpen && section switch
        {
            AppSection.Chat => _isChatPage,
            AppSection.Library => _isLibraryPage,
            AppSection.Plugins => _isPluginsPage,
            AppSection.Automation => _isAutomationPage,
            AppSection.Projects => _isProjectsPage,
            _ => false
        };
        if (sameSection)
        {
            return;
        }

        _isChatPage = section == AppSection.Chat;
        _isLibraryPage = section == AppSection.Library;
        _isCodeReviewDraftActive = false;
        _isPluginsPage = section == AppSection.Plugins;
        _isAutomationPage = section == AppSection.Automation;
        _isProjectsPage = section == AppSection.Projects;
        _isSettingsPage = false;
        IsSettingsOpen = false;
        OnPropertyChanged(nameof(IsChatPage));
        OnPropertyChanged(nameof(ShowChatPanelToggle));
        OnPropertyChanged(nameof(ShowHomeSidebar));
        OnPropertyChanged(nameof(ShowPluginsSidebar));
        OnPropertyChanged(nameof(ShowAutomationSidebar));
        OnPropertyChanged(nameof(HasSecondSidebar));
        OnPropertyChanged(nameof(ShowSidebarToggle));
        OnPropertyChanged(nameof(IsLibraryPage));
        OnPropertyChanged(nameof(IsPluginsPage));
        OnPropertyChanged(nameof(IsPluginsList));
        OnPropertyChanged(nameof(IsSkillsList));
        OnPropertyChanged(nameof(IsAutomationPage));
        OnPropertyChanged(nameof(IsProjectsPage));
        OnPropertyChanged(nameof(IsSettingsPage));
        OnPropertyChanged(nameof(ShowConversationHeader));
        OnPropertyChanged(nameof(HeaderTitle));
        OnPropertyChanged(nameof(SectionTitle));
        UpdatePinnedRailActiveState();
        if (section == AppSection.Plugins)
        {
            ClosePluginDetail();
            CloseSkillDetail();
            if (_isSkillsList)
            {
                _isSkillsList = false;
                OnPropertyChanged(nameof(IsSkillsList));
                OnPropertyChanged(nameof(IsPluginsList));
                OnPropertyChanged(nameof(SectionTitle));
            }
            RefreshPlugins();
            _ = RefreshPluginsAsync();
        }
        if (section == AppSection.Automation)
        {
            foreach (var automation in Automations)
            {
                automation.NotifyStateChanged();
            }
            ApplyAutomationFilter();
            if (SelectedAutomation is null || !Automations.Contains(SelectedAutomation))
            {
                SelectFirstAutomation();
            }
        }
        if (section == AppSection.Projects)
        {
            RebuildProjectRows();
        }
        if (section == AppSection.Library)
        {
            CloseLibraryViewer();
            RebuildVisibleLibraryItems();
        }
    }

    public void ToggleAddProjectPinned()
    {
        _state.IsAddProjectPinned = !_state.IsAddProjectPinned;
        SaveState();
        OnPropertyChanged(nameof(IsAddProjectPinned));
        RefreshPinnedRailItems();
    }

    /// <summary>Codex-style pinned shortcuts below the rail divider.</summary>
    public void RefreshPinnedRailItems()
    {
        var desired = new List<PinnedRailItemViewModel>(2);
        if (_state.IsAddProjectPinned)
        {
            desired.Add(new PinnedRailItemViewModel(isProject: true, label: Loc.T("项目"))
            {
                IsActive = false
            });
        }

        if (_state.IsCodeReviewPinned)
        {
            desired.Add(new PinnedRailItemViewModel(isProject: false, label: Loc.T("代码审查"))
            {
                IsActive = _isCodeReviewDraftActive
            });
        }

        if (PinnedRailItems.Count == desired.Count
            && PinnedRailItems.Zip(desired).All(pair =>
                pair.First.IsProject == pair.Second.IsProject
                && pair.First.Label == pair.Second.Label))
        {
            UpdatePinnedRailActiveState();
            return;
        }

        PinnedRailItems.Clear();
        foreach (var item in desired)
        {
            PinnedRailItems.Add(item);
        }
    }

    /// <summary>Keeps the pinned rail icons highlighted for the current section.</summary>
    public void UpdatePinnedRailActiveState()
    {
        foreach (var item in PinnedRailItems)
        {
            item.IsActive = item.IsProject ? _isProjectsPage : _isCodeReviewDraftActive;
        }
    }

    public void ToggleSearch() => IsSearchVisible = !IsSearchVisible;

    // ---- Codex-style notifications pane and command palette ----
    private string _reasoningEffort = "default";
    private string? _reasoningEffortPreview;
    private bool _isComposerEffortFlyoutOpen;
    private bool _webSearch = true;
    private bool _networkAccess = true;
    private bool _memoryEnabled = true;
    private bool _pluginsEnabled = true;
    private string _outputVerbosity = "default";
    private string _reasoningSummary = "auto";
    private string _personalStyle = "default";
    private string _warmth = "default";
    private string _enthusiasm = "default";
    private string _emojiUsage = "default";
    private string _visualAnswers = "default";
    private string _headingStyle = "default";
    private bool _quickAnswers = true;
    private string _customInstructionsDraft = string.Empty;
    private bool _loadingAgentSettings;

    public void ToggleRecent() => IsRecentExpanded = !IsRecentExpanded;

    /// <summary>Codex-style edit action: put a user message back into the composer.</summary>
    public void BeginEditUserMessage(ChatItemViewModel item)
    {
        if (!item.IsUser)
        {
            return;
        }

        Composer = item.Text;
        _rewindModelText = null;
        _editingUserItem = item.Seq is null ? null : item;
        RaiseEditState();
        if (item.Seq is null)
        {
            ErrorMessage = Loc.T("这条消息没有关联的事件记录（可能来自 fork 或导入），只能作为新消息发送。");
        }
    }

    /// <summary>Regenerates the reply by rewinding to the user message before it.</summary>
    public async Task RegenerateAsync(ChatItemViewModel assistant)
    {
        if (!assistant.IsAssistant)
        {
            return;
        }
        if (IsBusy)
        {
            ErrorMessage = Loc.T("请等待当前回合结束后再重新生成。");
            return;
        }
        if (!EnsureCanWriteCore())
        {
            return;
        }

        var index = Messages.IndexOf(assistant);
        ChatItemViewModel? target = null;
        for (var cursor = index - 1; cursor >= 0; cursor--)
        {
            if (Messages[cursor].IsUser)
            {
                target = Messages[cursor];
                break;
            }
        }
        if (target?.Seq is null)
        {
            ErrorMessage = Loc.T("无法定位这条回复对应的用户记录（可能已被压缩、来自 fork 或导入）。");
            return;
        }

        Composer = target.Text;
        _editingUserItem = target;
        _rewindModelText = string.IsNullOrWhiteSpace(target.ApiText) ? target.Text : target.ApiText;
        RaiseEditState();
        await SendAsync().ConfigureAwait(true);
    }

    /// <summary>Resends a user message, replacing it and every reply after it.</summary>
    public async Task ResendUserAsync(ChatItemViewModel user)
    {
        if (!user.IsUser)
        {
            return;
        }
        if (IsBusy)
        {
            ErrorMessage = Loc.T("请等待当前回合结束后再重新发送。");
            return;
        }
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (user.Seq is null)
        {
            ErrorMessage = Loc.T("无法定位这条消息（可能已被压缩、来自 fork 或导入）。");
            return;
        }

        Composer = user.Text;
        _editingUserItem = user;
        _rewindModelText = string.IsNullOrWhiteSpace(user.ApiText) ? user.Text : user.ApiText;
        RaiseEditState();
        await SendAsync().ConfigureAwait(true);
    }



    public void OpenSettings(SettingsPane? pane = null)
    {
        RefreshSettingsDraft();
        var target = pane
            ?? (Enum.TryParse<SettingsPane>(_state.LastSettingsPane, out var saved)
                ? saved
                : SettingsPane.General);
        SelectSettingsPane(target);
        IsSettingsOpen = true;
    }

    public void CloseSettings() => IsSettingsOpen = false;

    public void SelectSettingsPane(SettingsPane pane)
    {
        _settingsPane = pane;
        if (_state.LastSettingsPane != pane.ToString())
        {
            _state.LastSettingsPane = pane.ToString();
            SaveState();
        }
        OnPropertyChanged(nameof(IsSettingsGeneral));
        OnPropertyChanged(nameof(IsSettingsNotifications));
        OnPropertyChanged(nameof(IsSettingsAppearance));
        OnPropertyChanged(nameof(IsSettingsMemory));
        OnPropertyChanged(nameof(IsSettingsArchived));
        OnPropertyChanged(nameof(IsSettingsShortcuts));
        OnPropertyChanged(nameof(IsSettingsProviders));
        OnPropertyChanged(nameof(IsSettingsModels));
        OnPropertyChanged(nameof(IsSettingsUsage));
        OnPropertyChanged(nameof(IsSettingsConfig));
        OnPropertyChanged(nameof(IsSettingsImport));
        OnPropertyChanged(nameof(IsSettingsCloudPc));
        OnPropertyChanged(nameof(IsSettingsCodeReview));
        OnPropertyChanged(nameof(IsSettingsStorage));
        OnPropertyChanged(nameof(IsSettingsPersonalization));
        OnPropertyChanged(nameof(IsSettingsPlugins));
        OnPropertyChanged(nameof(IsSettingsPasswords));
        OnPropertyChanged(nameof(IsSettingsHooks));
        OnPropertyChanged(nameof(IsSettingsConnections));
        OnPropertyChanged(nameof(IsSettingsGit));
        OnPropertyChanged(nameof(IsSettingsEnvironments));
        OnPropertyChanged(nameof(IsSettingsWorktrees));
        OnPropertyChanged(nameof(IsSettingsAudit));
        OnPropertyChanged(nameof(SettingsPaneTitle));
        OnPropertyChanged(nameof(SettingsPaneSubtitle));
        OnPropertyChanged(nameof(HasSettingsPaneSubtitle));
        if (pane == SettingsPane.General)
        {
            _ = RefreshAgentSettingsAsync();
        }
        else if (pane == SettingsPane.Personalization)
        {
            _ = RefreshMemoryAsync();
            _ = RefreshAgentSettingsAsync();
        }
        else if (pane == SettingsPane.Import)
        {
            _ = DiscoverImportsAsync();
        }
        else if (pane == SettingsPane.Plugins)
        {
            _ = RefreshMcpToolsAsync();
            _ = RefreshPluginsAsync();
        }
        else if (pane == SettingsPane.Memory)
        {
            _ = RefreshMemoryAsync();
        }
        else if (pane == SettingsPane.Archived)
        {
            RefreshRecentSessions();
        }
        else if (pane == SettingsPane.Usage)
        {
            RefreshUsage();
        }
        else if (pane == SettingsPane.Providers)
        {
            _ = RefreshProvidersAsync(force: HasProviderCards, announce: false);
        }
        else if (pane == SettingsPane.Passwords)
        {
            RefreshCredentials();
        }
        else if (pane == SettingsPane.Hooks)
        {
            RefreshHooks();
        }
        else if (pane == SettingsPane.Git)
        {
            _ = RefreshGitAsync();
        }
        else if (pane == SettingsPane.Worktrees)
        {
            _ = RefreshWorktreesAsync();
        }
        else if (pane == SettingsPane.Config)
        {
            _ = RefreshConfigAsync();
            _ = RefreshAgentSettingsAsync();
        }
        else if (pane == SettingsPane.Storage)
        {
            _ = RefreshStorageAsync();
        }
        else if (pane == SettingsPane.Audit)
        {
            _ = RefreshAuditAsync();
        }
    }


    public void DismissError() => ErrorMessage = string.Empty;

    public void ReportError(string message) => ErrorMessage = message;


    /// <summary>Registers a copied plugin directory with the running Core.</summary>
    private void SetSettingsStatus(string message, bool isError)
    {
        SettingsStatus = message;
        _settingsStatusIsError = isError;
        OnPropertyChanged(nameof(HasSettingsStatus));
        OnPropertyChanged(nameof(IsSettingsStatusError));
        OnPropertyChanged(nameof(IsSettingsStatusSuccess));
    }



    private string ToUserFacingError(Exception error)
    {
        if (error is FileNotFoundException)
        {
            return Loc.T("未找到 kl-core 可执行文件，请先构建 Core 或设置 KL_CORE_PATH。");
        }
        if (error is JsonRpcException rpc)
        {
            return Loc.F("KL Core 返回错误：{0}", (rpc.Message));
        }
        if (error is IOException)
        {
            return Loc.F("与 KL Core 的连接中断：{0}", (error.Message));
        }
        return error.Message;
    }

    private static string TitleFromPrompt(string prompt)
    {
        var singleLine = string.Join(" ", prompt.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries));
        return singleLine.Length <= 36 ? singleLine : singleLine[..35] + "…";
    }

    private void ApplySearch()
    {
        var query = SearchText.Trim();
        var matches = query.Length == 0
            ? null
            : Workspaces.SelectMany(workspace => workspace.Sessions)
                .Where(session => session.Matches(query))
                .ToHashSet();
        foreach (var workspace in Workspaces)
        {
            workspace.ApplySearch(query, matches);
        }
        RefreshRecentSessions(matches);
        OnPropertyChanged(nameof(ShowNoSessions));
        OnPropertyChanged(nameof(ShowNoSearchResults));
    }


    /// <summary>Asks Core to create the workspace's AGENTS.md template.</summary>
    private async Task InitializeWorkspaceAsync(string path)
    {
        try
        {
            await _core.RequestAsync(
                Protocol.WorkspaceInit,
                new { path },
                CancellationToken.None).ConfigureAwait(true);
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException)
        {
            _dispatch(() => ReportError(Loc.F("无法初始化工作区：{0}", (error.Message))));
        }
    }

    private void SaveState(bool silent = false)
    {
        if (_stateImported)
        {
            RefreshRecentSessions();
            return;
        }

        try
        {
            _stateStore.Save(_state);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            if (!silent)
            {
                ErrorMessage = Loc.F("无法保存本地状态：{0}", (error.Message));
            }
        }

        RefreshRecentSessions();
    }
}

