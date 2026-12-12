using System.Collections.ObjectModel;
using Avalonia.Media;

namespace Kl.Gui.ViewModels;

/// <summary>One marketplace row: built-in catalog entry matched against local installs.</summary>
public sealed class MarketPluginRow : ObservableObject
{
    private PluginItemViewModel? _installedPlugin;

    public MarketPluginRow(string name, string description, int accent)
    {
        Name = name;
        Description = description;
        Accent = accent;
        TileFill = new SolidColorBrush(Color.Parse(TileColors[Math.Abs(accent) % TileColors.Length]));
    }

    private static readonly string[] TileColors =
    [
        "#E5484D", "#30A46C", "#3E63DD", "#F76B15",
        "#8E4EC6", "#12A594", "#E93D82", "#697177",
    ];

    public string Name { get; }
    public string Description { get; }

    /// <summary>0-7 tile color seed; stable per name.</summary>
    public int Accent { get; }

    public SolidColorBrush TileFill { get; }

    public string Glyph => string.IsNullOrEmpty(Name) ? "?" : Name[..1].ToUpperInvariant();

    public PluginItemViewModel? InstalledPlugin
    {
        get => _installedPlugin;
        set
        {
            if (SetProperty(ref _installedPlugin, value))
            {
                OnPropertyChanged(nameof(IsInstalled));
            }
        }
    }

    public bool IsInstalled => InstalledPlugin is not null;

    public bool Matches(string query) =>
        query.Length == 0
        || Name.Contains(query, StringComparison.OrdinalIgnoreCase)
        || Description.Contains(query, StringComparison.OrdinalIgnoreCase);
}

/// <summary>One collapsible marketplace section (热门, 新品推荐, ...).</summary>
public sealed class MarketSection : ObservableObject
{
    private bool _isExpanded = true;

    public MarketSection(string title, IEnumerable<MarketPluginRow> rows)
    {
        Title = title;
        Rows = [.. rows];
    }

    public string Title { get; }
    public ObservableCollection<MarketPluginRow> Rows { get; } = [];

    public bool IsExpanded
    {
        get => _isExpanded;
        set => SetProperty(ref _isExpanded, value);
    }

    public void Toggle() => IsExpanded = !IsExpanded;
}

/// <summary>Built-in plugin marketplace catalog mirroring the Codex directory.</summary>
public static class PluginMarketplace
{
    public static readonly IReadOnlyList<(string Title, IReadOnlyList<(string Name, string Description)> Rows)> Catalog =
    [
        ("热门",
        [
            ("Gmail", "Read and manage Gmail"),
            ("Google Drive", "Drive, Docs, Sheets or Slides"),
            ("Google Calendar", "Manage Google Calendar events"),
            ("Outlook Email", "Triage Outlook inboxes"),
            ("GitHub", "Triage PRs, issues, CI, and publish flows"),
            ("Health", "Explore your health data"),
        ]),
        ("新品推荐",
        [
            ("Shop", "Shop millions of stores"),
            ("Booking.com", "Find all best stays and more."),
            ("iCloud Mail", "Read and manage iCloud email"),
            ("iCloud Calendar", "Read and manage iCloud events"),
            ("ElevenLabs", "Voice agents and media"),
            ("Tripsy", "Plan and organize your trips"),
        ]),
        ("小型企业",
        [
            ("Dropbox", "Find, create, and take action"),
            ("HubSpot", "Insights to action in HubSpot"),
            ("Stripe", "Accept payments, grow revenue."),
            ("Canva", "Create, review, edit designs"),
            ("Gusto", "People and payroll, made easy"),
            ("ChatGPT Ads Manager", "Manage ads and performance"),
        ]),
        ("Real Estate",
        [
            ("Real Estate Agent", "Grow your real estate business"),
            ("Follow Up Boss", "Your real estate CRM assistant"),
            ("Cloze", "AI-driven real estate platform"),
            ("BoldTrail", "Take action with BoldTrail"),
            ("BoldTrail BackOffice", "Real estate back office"),
            ("Docusign", "Manage contracts from ChatGPT"),
        ]),
        ("效率",
        [
            ("Notion", "Create docs, tasks, databases"),
            ("Firecrawl", "Search and extract web data"),
            ("Metricool", "Analyze and schedule posts"),
            ("SharePoint", "Summarize SharePoint content"),
            ("Dropbox", "Find, create, and take action"),
            ("Outlook Calendar", "Manage Outlook schedules"),
        ]),
        ("沟通",
        [
            ("Slack", "Read and manage Slack"),
            ("Hostinger Mail", "Use Hostinger Mail"),
            ("Teams", "Summarize Teams and follow up"),
            ("Zoom", "Insights from Zoom"),
            ("Rhythm AI Personality Tuner", "Tune how ChatGPT talks to you"),
            ("Mailopoly Inbox", "Search, send emails & messages"),
        ]),
    ];
}
