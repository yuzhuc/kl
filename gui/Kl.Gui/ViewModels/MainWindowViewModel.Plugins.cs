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
    public async Task InstallPluginAsync(string path)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (IsRemoteCore)
        {
            PluginStatus = RemoteDisabled(Loc.T("插件安装"));
            return;
        }
        try
        {
            await _core.InstallPluginAsync(path, CancellationToken.None).ConfigureAwait(true);
            await RefreshPluginsAsync().ConfigureAwait(true);
            PluginStatus = Loc.T("插件已载入 KL Core。");
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            PluginStatus = Loc.F("插件文件已复制，但 KL Core 未能载入：{0}", (error.Message));
        }
    }

    /// <summary>Asks Core to reload a plugin's manifest and sidecar.</summary>
    public async Task ReloadPluginAsync(PluginItemViewModel plugin)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        try
        {
            await _core.ReloadPluginAsync(plugin.Id, CancellationToken.None).ConfigureAwait(true);
            await RefreshPluginsAsync().ConfigureAwait(true);
            PluginStatus = Loc.F("已重新载入 {0}。", (plugin.Name));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            PluginStatus = Loc.F("无法重新载入 {0}：{1}", (plugin.Name), (error.Message));
        }
    }

    private IReadOnlyList<CorePluginRow>? _corePlugins;

    public void RefreshPlugins()
    {
        _corePlugins = null;
        ApplyPluginRows();
    }

    /// <summary>Merges the local manifests with Core's installed/enabled plugin list.</summary>
    public async Task RefreshPluginsAsync()
    {
        try
        {
            var result = await _core.ListPluginsAsync(CancellationToken.None).ConfigureAwait(false);
            var rows = ParseCorePlugins(result);
            _dispatch(() =>
            {
                _corePlugins = rows;
                ApplyPluginRows();
            });
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            _dispatch(() => PluginStatus = Loc.F("无法从 KL Core 读取插件：{0}", (error.Message)));
        }
    }

    private void ApplyPluginRows()
    {
        IReadOnlyList<LocalPluginInfo> local;
        try
        {
            local = _pluginCatalogService.Load();
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            _allPlugins = [];
            PluginStatus = Loc.F("无法读取插件目录：{0}", (error.Message));
            ApplyPluginFilter(keepStatus: true);
            return;
        }

        var rows = new List<PluginItemViewModel>();
        if (_corePlugins is { Count: > 0 } core)
        {
            var matched = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var plugin in core)
            {
                var manifest = local.FirstOrDefault(candidate =>
                    string.Equals(candidate.Name, plugin.Id, StringComparison.OrdinalIgnoreCase)
                    || string.Equals(
                        Path.GetFileName(Path.GetDirectoryName(candidate.ManifestPath)),
                        plugin.Id,
                        StringComparison.OrdinalIgnoreCase));
                if (manifest is not null)
                {
                    matched.Add(manifest.ManifestPath);
                }

                var row = new PluginItemViewModel(
                    plugin.Id,
                    manifest?.Name ?? plugin.Id,
                    manifest?.Version ?? plugin.Version,
                    manifest?.Description ?? plugin.Detail ?? plugin.KindLabel,
                    manifest?.ManifestPath ?? string.Empty,
                    plugin.KindLabel,
                    plugin.Enabled,
                    plugin.Healthy,
                    plugin.Enabled
                        ? plugin.Healthy ? Loc.T("已启用") : Loc.T("运行异常")
                        : Loc.T("已停用"));
                if (manifest is not null)
                {
                    row.Author = manifest.Author;
                    row.Category = manifest.Category;
                    row.Website = manifest.Website;
                    row.Capabilities = manifest.Capabilities;
                    row.HasHooks = manifest.HasHooks;
                }

                rows.Add(row);
            }

            foreach (var manifest in local.Where(item => !matched.Contains(item.ManifestPath)))
            {
                rows.Add(new PluginItemViewModel(manifest)
                {
                    StatusText = Loc.T("Core 未加载")
                });
            }
        }
        else
        {
            rows.AddRange(local.Select(manifest => new PluginItemViewModel(manifest)));
        }

        _allPlugins = rows;
        ApplyPluginFilter();
    }

    private static IReadOnlyList<CorePluginRow> ParseCorePlugins(JsonElement result)
    {
        var rows = new List<CorePluginRow>();
        if (result.ValueKind != JsonValueKind.Object
            || !result.TryGetProperty("plugins", out var plugins)
            || plugins.ValueKind != JsonValueKind.Array)
        {
            return rows;
        }

        foreach (var plugin in plugins.EnumerateArray())
        {
            if (!plugin.TryGetProperty("id", out var id) || id.GetString() is not { Length: > 0 } value)
            {
                continue;
            }

            var kind = plugin.TryGetProperty("kind", out var kindValue)
                ? kindValue.GetString() ?? "plugin"
                : "plugin";
            var version = plugin.TryGetProperty("version", out var versionValue)
                ? versionValue.GetString() ?? string.Empty
                : string.Empty;
            var enabled = !plugin.TryGetProperty("enabled", out var enabledValue)
                || enabledValue.ValueKind == JsonValueKind.True;
            var healthy = !plugin.TryGetProperty("healthy", out var healthyValue)
                || healthyValue.ValueKind == JsonValueKind.True;
            var detail = plugin.TryGetProperty("detail", out var detailValue)
                ? detailValue.GetString()
                : null;
            rows.Add(new CorePluginRow(
                value,
                string.Equals(kind, "provider", StringComparison.OrdinalIgnoreCase) ? "Provider" : Loc.T("工具"),
                version,
                enabled,
                healthy,
                detail));
        }

        return rows;
    }

    /// <summary>Enables or disables a plugin through Core and updates the row.</summary>
    public async Task SetPluginEnabledAsync(PluginItemViewModel plugin, bool enabled)
    {
        if (!EnsureCanWriteCore())
        {
            return;
        }
        if (!plugin.CanToggle || plugin.Enabled == enabled)
        {
            return;
        }

        try
        {
            await _core.SetPluginEnabledAsync(plugin.Id, enabled, CancellationToken.None)
                .ConfigureAwait(true);
            plugin.Enabled = enabled;
            plugin.StatusText = enabled ? Loc.T("已启用") : Loc.T("已停用");
            PluginStatus = Loc.F("已{0} {1}。", (enabled ? Loc.T("启用") : Loc.T("停用")), (plugin.Name));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or NotSupportedException)
        {
            plugin.Enabled = !enabled;
            PluginStatus = Loc.F("无法更新 {0}：{1}", (plugin.Name), (error.Message));
        }
    }

    private bool _isPluginsSidebarSearchVisible;
    private string _pluginsSidebarSearch = string.Empty;
    private bool _isPersonalPlugins;
    private bool _isSystemSkillsExpanded = true;

    public bool IsSystemSkillsExpanded
    {
        get => _isSystemSkillsExpanded;
        set => SetProperty(ref _isSystemSkillsExpanded, value);
    }

    public void ToggleSystemSkills() => IsSystemSkillsExpanded = !IsSystemSkillsExpanded;

    /// <summary>Installed plugins shown in the 自定义 sidebar.</summary>
    public ObservableCollection<PluginItemViewModel> SidebarInstalledPlugins { get; } = [];

    public bool IsPluginsSidebarSearchVisible
    {
        get => _isPluginsSidebarSearchVisible;
        set => SetProperty(ref _isPluginsSidebarSearchVisible, value);
    }

    public void TogglePluginsSidebarSearch() =>
        IsPluginsSidebarSearchVisible = !IsPluginsSidebarSearchVisible;

    public string PluginsSidebarSearch
    {
        get => _pluginsSidebarSearch;
        set
        {
            if (SetProperty(ref _pluginsSidebarSearch, value))
            {
                ApplyPluginsSidebarFilter();
            }
        }
    }

    private void ApplyPluginsSidebarFilter()
    {
        var query = _pluginsSidebarSearch.Trim();
        SidebarInstalledPlugins.Clear();
        foreach (var plugin in _allPlugins)
        {
            if (query.Length > 0
                && !plugin.Name.Contains(query, StringComparison.OrdinalIgnoreCase)
                && !plugin.Description.Contains(query, StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }

            SidebarInstalledPlugins.Add(plugin);
        }
    }

    public bool IsPersonalPlugins
    {
        get => _isPersonalPlugins;
        private set
        {
            if (SetProperty(ref _isPersonalPlugins, value))
            {
                OnPropertyChanged(nameof(IsPublicPlugins));
            }
        }
    }

    public bool IsPublicPlugins => !_isPersonalPlugins;

    public void ShowPublicPlugins() => IsPersonalPlugins = false;

    public void ShowPersonalPlugins() => IsPersonalPlugins = true;

    /// <summary>Marketplace sections filtered by the main search box.</summary>
    public ObservableCollection<MarketSection> MarketSections { get; } = [];

    public bool ShowNoMarketMatches => _pluginSearch.Trim().Length > 0 && MarketSections.Count == 0;

    private void RebuildMarketSections()
    {
        var query = _pluginSearch.Trim();
        var expanded = MarketSections.ToDictionary(section => section.Title, section => section.IsExpanded);
        MarketSections.Clear();
        foreach (var (title, rows) in PluginMarketplace.Catalog)
        {
            var section = new MarketSection(title, []);
            foreach (var (name, description) in rows)
            {
                var row = new MarketPluginRow(name, description, Math.Abs(name.GetHashCode()) % 8);
                row.InstalledPlugin = _allPlugins.FirstOrDefault(plugin =>
                    string.Equals(plugin.Name, name, StringComparison.OrdinalIgnoreCase)
                    || string.Equals(plugin.Id, name, StringComparison.OrdinalIgnoreCase));
                if (row.Matches(query))
                {
                    section.Rows.Add(row);
                }
            }

            if (section.Rows.Count == 0)
            {
                continue;
            }

            if (expanded.TryGetValue(title, out var wasExpanded))
            {
                section.IsExpanded = wasExpanded;
            }

            MarketSections.Add(section);
        }

        OnPropertyChanged(nameof(ShowNoMarketMatches));
    }

    private sealed record CorePluginRow(
        string Id,
        string KindLabel,
        string Version,
        bool Enabled,
        bool Healthy,
        string? Detail);

    private void ApplyPluginFilter(bool keepStatus = false)
    {
        var query = _pluginSearch.Trim();
        var matches = query.Length == 0
            ? _allPlugins
            : _allPlugins.Where(plugin =>
                plugin.Name.Contains(query, StringComparison.OrdinalIgnoreCase)
                || plugin.Description.Contains(query, StringComparison.OrdinalIgnoreCase)).ToList();
        Plugins.Clear();
        foreach (var plugin in matches)
        {
            Plugins.Add(plugin);
        }
        if (!keepStatus)
        {
            PluginStatus = _allPlugins.Count == 0
                ? Loc.T("尚未发现本地插件。将插件目录放入上方路径后点击刷新。")
                : query.Length == 0
                    ? Loc.F("已发现 {0} 个本地插件。", (_allPlugins.Count))
                    : Loc.F("找到 {0} 个匹配插件。", (Plugins.Count));
        }
        OnPropertyChanged(nameof(HasPlugins));
        OnPropertyChanged(nameof(ShowNoPlugins));
        OnPropertyChanged(nameof(ShowNoPluginMatches));
        OnPropertyChanged(nameof(PluginDirectoryPath));
        ApplyPluginsSidebarFilter();
        RebuildMarketSections();
    }

    private string _skillsSearch = string.Empty;
    private PluginItemViewModel? _selectedPlugin;

    /// <summary>Skills filtered by the skills tab search box.</summary>
    public ObservableCollection<SkillRow> VisibleSkills { get; } = [];

    public string SkillsSearch
    {
        get => _skillsSearch;
        set
        {
            if (SetProperty(ref _skillsSearch, value))
            {
                ApplySkillFilter();
            }
        }
    }

    public bool ShowNoSkillMatches =>
        _skillsSearch.Trim().Length > 0 && VisibleSkills.Count == 0 && Skills.Count > 0;

    private void ApplySkillFilter()
    {
        var query = _skillsSearch.Trim();
        VisibleSkills.Clear();
        foreach (var skill in Skills)
        {
            if (query.Length > 0 && !skill.Name.Contains(query, StringComparison.OrdinalIgnoreCase) && !skill.Description.Contains(query, StringComparison.OrdinalIgnoreCase))
            {
                continue;
            }
            VisibleSkills.Add(skill);
        }
        OnPropertyChanged(nameof(ShowNoSkillMatches));
    }

    public PluginItemViewModel? SelectedPlugin
    {
        get => _selectedPlugin;
        private set => SetProperty(ref _selectedPlugin, value);
    }

    public bool ShowPluginDetail => SelectedPlugin is not null;

    public void OpenPluginDetail(PluginItemViewModel plugin)
    {
        foreach (var item in _allPlugins)
        {
            item.IsSelected = ReferenceEquals(item, plugin);
        }

        SelectedPlugin = plugin;
        SelectedPluginSkills = PluginSkillsFor(plugin);
        OnPropertyChanged(nameof(ShowPluginDetail));
        OnPropertyChanged(nameof(SelectedPluginSkills));
        OnPropertyChanged(nameof(HasPluginSkills));
        OnPropertyChanged(nameof(SelectedPluginSkillCount));
        OnPropertyChanged(nameof(SelectedPluginByline));
    }

    public void ClosePluginDetail()
    {
        if (SelectedPlugin is null)
        {
            return;
        }

        foreach (var item in _allPlugins)
        {
            item.IsSelected = false;
        }

        SelectedPlugin = null;
        SelectedPluginSkills = [];
        OnPropertyChanged(nameof(ShowPluginDetail));
        OnPropertyChanged(nameof(SelectedPluginSkills));
        OnPropertyChanged(nameof(HasPluginSkills));
        OnPropertyChanged(nameof(SelectedPluginSkillCount));
        OnPropertyChanged(nameof(SelectedPluginByline));
    }

    /// <summary>Skills belonging to the open plugin (name-prefix heuristic).</summary>
    public IReadOnlyList<SkillRow> SelectedPluginSkills { get; private set; } = [];

    public bool HasPluginSkills => SelectedPluginSkills.Count > 0;

    public string SelectedPluginByline =>
        SelectedPlugin is null ? string.Empty
        : SelectedPlugin.HasAuthor
            ? Loc.F("由 {0} 发布 · {1}", (SelectedPlugin.Author), (SelectedPlugin.Description))
            : SelectedPlugin.Description;

    public int SelectedPluginSkillCount => SelectedPluginSkills.Count;

    public IReadOnlyList<SkillRow> HeroSkills => SelectedPluginSkills.Take(3).ToList();

    private IReadOnlyList<SkillRow> PluginSkillsFor(PluginItemViewModel plugin)
    {
        var name = plugin.Name.Trim();
        if (name.Length == 0)
        {
            return [];
        }

        return Skills
            .Where(skill => skill.Name.StartsWith(name, StringComparison.OrdinalIgnoreCase)
                || skill.Name.Contains(name, StringComparison.OrdinalIgnoreCase))
            .ToList();
    }

    /// <summary>Inserts a skill slash-command into the composer and jumps to chat.</summary>
    public void TryPlugin(string? skillName = null)
    {
        var skill = skillName?.Trim();
        if (skill?.Length == 0)
        {
            skill = null;
        }

        skill ??= SelectedPluginSkills.FirstOrDefault()?.Name ?? SelectedPlugin?.Name;
        if (string.IsNullOrWhiteSpace(skill))
        {
            Navigate(AppSection.Chat);
            return;
        }

        var mention = "/" + skill.Trim().Replace(" ", "-", StringComparison.Ordinal) + " ";
        Composer = string.IsNullOrWhiteSpace(Composer) ? mention : Composer + "\n" + mention;
        CloseSkillDetail();
        Navigate(AppSection.Chat);
    }

    public void OpenPluginSettings() => OpenSettings(SettingsPane.Plugins);

    /// <summary>Installs a marketplace row when its files already exist locally.</summary>
    public async Task InstallMarketPluginAsync(MarketPluginRow row)
    {
        if (row.InstalledPlugin is not null)
        {
            OpenPluginDetail(row.InstalledPlugin);
            return;
        }

        IReadOnlyList<LocalPluginInfo> local;
        try
        {
            local = _pluginCatalogService.Load();
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            PluginStatus = Loc.F("无法读取插件目录：{0}", (error.Message));
            return;
        }

        var manifest = local.FirstOrDefault(candidate =>
            string.Equals(candidate.Name, row.Name, StringComparison.OrdinalIgnoreCase));
        if (manifest is null)
        {
            PluginStatus = Loc.F("“{0}”需要从插件市场安装。", (row.Name));
            return;
        }

        await InstallPluginAsync(Path.GetDirectoryName(manifest.ManifestPath) ?? manifest.ManifestPath)
            .ConfigureAwait(true);
    }
}
