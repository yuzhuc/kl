using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed class PluginItemViewModel : ObservableObject
{
    private bool _enabled;
    private string _statusText = Loc.T("本地文件");

    public PluginItemViewModel(LocalPluginInfo plugin)
    {
        Id = plugin.Name;
        Name = plugin.Name;
        Version = plugin.Version;
        Description = plugin.Description;
        ManifestPath = plugin.ManifestPath;
        Author = plugin.Author;
        Category = plugin.Category;
        Website = plugin.Website;
        Capabilities = plugin.Capabilities;
        HasHooks = plugin.HasHooks;
    }

    public PluginItemViewModel(
        string id,
        string name,
        string version,
        string description,
        string manifestPath,
        string kindLabel,
        bool enabled,
        bool healthy,
        string statusText)
    {
        Id = id;
        Name = name;
        Version = version;
        Description = description;
        ManifestPath = manifestPath;
        KindLabel = kindLabel;
        _enabled = enabled;
        _statusText = statusText;
        Healthy = healthy;
    }

    public string Id { get; set; }
    public string Author { get; set; } = string.Empty;
    public string Category { get; set; } = string.Empty;
    public string Website { get; set; } = string.Empty;
    public string Capabilities { get; set; } = string.Empty;
    public bool HasHooks { get; set; }
    public bool HasAuthor => Author.Length > 0;
    public bool HasCategory => Category.Length > 0;
    public bool HasWebsite => Website.Length > 0;
    public bool HasCapabilities => Capabilities.Length > 0;
    public bool Installed => ManifestPath.Length > 0;
    public string Name { get; }
    public string Version { get; }
    public string Description { get; }
    public string ManifestPath { get; }
    public string KindLabel { get; } = Loc.T("插件");
    public bool Healthy { get; } = true;
    public bool CanToggle => Id.Length > 0;

    /// <summary>First character shown on the installed-tab dock tile.</summary>
    public string TileGlyph => string.IsNullOrEmpty(Name) ? "?" : Name[..1].ToUpperInvariant();

    public bool Enabled
    {
        get => _enabled;
        set
        {
            if (SetProperty(ref _enabled, value))
            {
                OnPropertyChanged(nameof(IsDisabled));
            }
        }
    }

    public bool IsDisabled => !Enabled;

    private bool _isSelected;

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }

    public string StatusText
    {
        get => _statusText;
        set => SetProperty(ref _statusText, value);
    }
}
