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
            ("Canva", "Create, review, edit designs"),
            ("GitHub", "Triage PRs, issues, CI, and publish flows"),
            ("Notion", "Create docs, tasks, databases"),
            ("Gmail", "Read and manage Gmail"),
            ("Data", "Answer questions with data"),
            ("Shopify", "Create and manage your store"),
        ]),
        ("新品推荐",
        [
            ("DoorDash", "Food ordering at your fingers"),
            ("Instacart", "Groceries and more delivered"),
            ("Shop", "Shop millions of stores"),
            ("Best Buy", "Discovery & suggestions"),
            ("sweetgreen", "Your next meal starts here"),
            ("American Express", "Find and add Amex Offers"),
        ]),
        ("小型企业",
        [
            ("Dropbox", "Find, create, and take action"),
            ("Intuit QuickBooks", "Accounting Payments & Payroll"),
            ("HubSpot", "Insights to action in HubSpot"),
            ("Stripe", "Accept payments, grow revenue."),
            ("Canva", "Create, review, edit designs"),
            ("Gusto", "People and payroll, made easy"),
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
            ("monday.com", "Manage projects, tasks & CRM"),
            ("Google Calendar", "Manage Google Calendar events"),
            ("Sites", "Build interactive site previews"),
            ("Firecrawl", "Search and extract web data"),
            ("OneNote", "Read, export, organize, and safely update OneNote"),
            ("ElevenLabs", "Voice agents and media"),
        ]),
        ("沟通",
        [
            ("Rhythm AI Personality Tuner", "Tune how ChatGPT talks to you"),
            ("Outlook Email", "Triage Outlook inboxes"),
            ("Slack", "Read and manage Slack"),
            ("Werify", "Your WhatsApp archive"),
            ("Front", "Triage and reply to customers"),
            ("Teams", "Summarize Teams and follow up"),
        ]),
        ("创意",
        [
            ("OpenArt", "AI creative studio for all"),
            ("Descript", "Edit video by chatting"),
            ("Creative Production", "Create marketing visuals from a brief or product image."),
            ("HeyGen Computer", "Create videos, voice & avatars"),
            ("Pollo AI", "Create and edit video & image"),
            ("Magnific", "Create images, video and audio"),
        ]),
        ("开发者工具",
        [
            ("Vercel", "Build and deploy apps"),
            ("Base44", "Build apps & websites by chat"),
            ("Remote Desktop Commander", "Use your computer from chat"),
            ("TinyFish", "Find and complete web tasks"),
            ("Supabase", "Manage and query databases"),
            ("Replit", "Turn your ideas into real apps"),
        ]),
        ("医疗健康",
        [
            ("Hevy", "Gym workout plans and insights"),
            ("COROS", "Know your training. Plan ahead"),
            ("Health", "Explore your health data"),
            ("Calorie Tracker", "Track your food and calories"),
            ("Fitness AI Connector", "AI coach for your Garmin data"),
            ("freddy health", "Health memory & workout plans"),
        ]),
        ("金融",
        [
            ("Finances", "Personalized finance insights"),
            ("Public Equity Investing", "Public equity research"),
            ("Binance", "Explore Binance market data"),
            ("Longbridge", "Stock quotes, financial data"),
            ("Bigdata.com", "Finance research, news & data"),
            ("Intuit QuickBooks", "Accounting Payments & Payroll"),
        ]),
        ("旅行",
        [
            ("Trip.com", "All-in-one Travel Companion"),
            ("Skyscanner", "Find cheap flights"),
            ("Expedia", "Plan travel, flights & hotels"),
            ("Booking.com", "Find all best stays and more."),
            ("Travel Vibes: Trip Itineraries", "Plan & organize multiday trips"),
            ("AnyWhereMap - Navigate+Locate", "Find/Explore Places+Locations"),
        ]),
        ("娱乐",
        [
            ("Chessy", "Play Chess Against ChatGPT"),
            ("Apple Music", "Build playlists and find music"),
            ("Daily Tarot", "Draw cards and reflect"),
            ("Smart Chess:Train+Learn to win", "Play+improve: coach+strategy"),
            ("DraftKings", "Sports Scores: NFL NBA MLB NHL"),
            ("SoundBreak", "Create AI songs with artists"),
        ]),
        ("教育",
        [
            ("Consensus", "Search peer-reviewed research"),
            ("SciSpace", "For science and research"),
            ("Explain Video Generator", "Create AI explainer videos"),
            ("Zotero", "Find papers and add citations from Zotero"),
            ("Sider Scholar", "Search Papers & Research"),
            ("Wolfram", "Add computation & knowledge"),
        ]),
        ("销售",
        [
            ("Apollo.io", "Find buyers and close deals"),
            ("HubSpot", "Insights to action in HubSpot"),
            ("Zoho CRM", "Automate Sales Operations"),
            ("ZoomInfo", "B2B data and GTM insights"),
            ("Pipedrive", "Work with your Pipedrive CRM"),
            ("Gong", "Gong MCP Server"),
        ]),
        ("业务与运营",
        [
            ("vidIQ", "Grow on YouTube, IG & TikTok"),
            ("Indeed Job Search", "Find jobs tailored for you"),
            ("Wix", "Create your own website"),
            ("Upwork", "Hire and find work on Upwork"),
            ("WordPress", "Build & publish with WordPress"),
            ("Sales", "Practical workflows for sales"),
        ]),
        ("数据与分析",
        [
            ("TubeAlfred", "Research YouTube videos"),
            ("GSC Wizard - SEO analysis", "Search Console, Bing and GA4"),
            ("GSC SEO & Content Planner", "Analyze Search Console SEO"),
            ("ProfitTree", "Etsy analytics for sellers"),
            ("Microsoft Power BI", "Explore and author analytics in your browser"),
            ("BigQuery", "Query and manage BigQuery"),
        ]),
        ("科学研究",
        [
            ("Undermind", "Find and read research papers"),
            ("Life Sciences Literature", "Find biomedical papers, preprints, and open-access full text"),
            ("NGS Analysis Workbench", "Analyze sequencing data"),
            ("Life Sciences Databases", "Query structured public life-science databases"),
            ("Molecular Structure Viewer", "Visualize and interact with molecular structures."),
            ("Proto", "Biological AI models and tools"),
        ]),
        ("安全",
        [
            ("Codex Security", "Security scanning for your codebase"),
            ("Malwarebytes", "Verify links, domains, phones."),
            ("Daybreak", "Find and fix vulnerabilities"),
            ("AJAXX Data Scrubber", "Remove exposed personal data"),
            ("Ansvar Gateway", "Laws, Security and Compliance"),
            ("Bitdefender", "Digital security tools"),
        ]),
        ("其他",
        [
            ("LinkedIn", "Find the right professional"),
            ("Walmart", "Shop everyday low prices"),
            ("Zillow", "Buy, rent, and sell homes"),
            ("Luma", "Find and manage events"),
            ("Astrologic", "Birth charts and horoscopes"),
            ("TriAstra Astrology & Saju", "Birth Chart & Vedic Horoscope"),
        ]),
    ];
}
