using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Shapes = Avalonia.Controls.Shapes;
using Avalonia.Threading;

namespace Kl.Gui;

public partial class MainWindow : Window
{
    private Views.MainOverlaysView? _mainOverlays;
    private Popup? _productMenuPopup;
    private Border? _productMenuCard;
    private Popup? _notificationMenuPopup;
    private Border? _notificationMenuCard;
    private Popup? _workspaceMenuPopup;
    private Border? _workspaceMenuCard;
    private Popup? _pinnedSectionMenuPopup;
    private Border? _pinnedSectionMenuCard;
    private Popup? _composerMenuPopup;
    private Border? _composerMenuCard;
    private TextBlock? _composerMenuHeader;
    private StackPanel? _composerMenuItems;
    private Popup? _morePopup;
    private Border? _moreMenuCard;
    private Shapes.Path? _pinProjectGlyph;
    private Shapes.Path? _pinReviewGlyph;
    private Grid SectionMenuOverlay = null!;
    private Canvas SectionMenuCanvas = null!;
    private StackPanel SectionMenuStack = null!;
    private Border ProjectSectionMenuCard = null!;
    private Border ProjectSectionSubmenuCard = null!;
    private StackPanel OrganizeSidebarOptions = null!;
    private StackPanel SessionSortOptions = null!;
    private Canvas PreviewCanvas = null!;
    private Border DropIndicator = null!;
    private Border SessionPreviewCard = null!;
    private Border WorkspacePreviewCard = null!;
    private TextBox PaletteSearchBox = null!;
    private StackPanel? PaletteResultsPanel;
    private TextBox RenameBox = null!;
    private TextBox ProjectNameBox = null!;
    private TextBox AutomationPromptBox = null!;
    private Border ToastHost = null!;
    private Shapes.Path ToastIcon = null!;
    private TextBlock ToastText = null!;

    /// <summary>Inflates dialogs, palette, previews and toast on first use instead of at startup.</summary>
    internal void EnsureMainOverlays()
    {
        if (_mainOverlays is not null)
        {
            return;
        }
        _mainOverlays = new Views.MainOverlaysView();
        MainOverlaysHost.Content = _mainOverlays;
        SectionMenuOverlay = _mainOverlays.FindControl<Grid>("SectionMenuOverlay")!;
        SectionMenuCanvas = _mainOverlays.FindControl<Canvas>("SectionMenuCanvas")!;
        SectionMenuStack = _mainOverlays.FindControl<StackPanel>("SectionMenuStack")!;
        ProjectSectionMenuCard = _mainOverlays.FindControl<Border>("ProjectSectionMenuCard")!;
        ProjectSectionSubmenuCard = _mainOverlays.FindControl<Border>("ProjectSectionSubmenuCard")!;
        OrganizeSidebarOptions = _mainOverlays.FindControl<StackPanel>("OrganizeSidebarOptions")!;
        SessionSortOptions = _mainOverlays.FindControl<StackPanel>("SessionSortOptions")!;
        PreviewCanvas = _mainOverlays.FindControl<Canvas>("PreviewCanvas")!;
        DropIndicator = _mainOverlays.FindControl<Border>("DropIndicator")!;
        SessionPreviewCard = _mainOverlays.FindControl<Border>("SessionPreviewCard")!;
        WorkspacePreviewCard = _mainOverlays.FindControl<Border>("WorkspacePreviewCard")!;
        PaletteSearchBox = _mainOverlays.FindControl<TextBox>("PaletteSearchBox")!;
        PaletteResultsPanel = _mainOverlays.FindControl<StackPanel>("PaletteResultsPanel");
        RenameBox = _mainOverlays.FindControl<TextBox>("RenameBox")!;
        ProjectNameBox = _mainOverlays.FindControl<TextBox>("ProjectNameBox")!;
        AutomationPromptBox = _mainOverlays.FindControl<TextBox>("AutomationPromptBox")!;
        ToastHost = _mainOverlays.FindControl<Border>("ToastHost")!;
        ToastIcon = _mainOverlays.FindControl<Shapes.Path>("ToastIcon")!;
        ToastText = _mainOverlays.FindControl<TextBlock>("ToastText")!;
        _productMenuPopup = Req<Popup>("ProductMenuPopup");
        _productMenuCard = Req<Border>("ProductMenuCard");
        _notificationMenuPopup = Req<Popup>("NotificationMenuPopup");
        _notificationMenuCard = Req<Border>("NotificationMenuCard");
        _workspaceMenuPopup = Req<Popup>("WorkspaceMenuPopup");
        _workspaceMenuCard = Req<Border>("WorkspaceMenuCard");
        _pinnedSectionMenuPopup = Req<Popup>("PinnedSectionMenuPopup");
        _pinnedSectionMenuCard = Req<Border>("PinnedSectionMenuCard");
        _composerMenuPopup = Req<Popup>("ComposerMenuPopup");
        _composerMenuCard = Req<Border>("ComposerMenuCard");
        _composerMenuHeader = Req<TextBlock>("ComposerMenuHeader");
        _composerMenuItems = Req<StackPanel>("ComposerMenuItems");
        _morePopup = Req<Popup>("MorePopup");
        _moreMenuCard = Req<Border>("MoreMenuCard");
        _pinProjectGlyph = Req<Shapes.Path>("PinProjectGlyph");
        _pinReviewGlyph = Req<Shapes.Path>("PinReviewGlyph");
        // Popup contents live in their own visual tree: DataContext and targets are set here,
        // not in XAML, so first-frame XAML stays small.
        ProductMenuPopup.PlacementTarget = ProductMenuButton;
        ProductMenuPopup.DataContext = _viewModel;
        NotificationMenuPopup.DataContext = _viewModel;
        MoreMenuCard.DataContext = _viewModel;
        PinnedSectionMenuCard.DataContext = _viewModel;
        MorePopup.PlacementTarget = MoreButton;
        ComposerMenuPopup.PlacementTarget = ComposerCard;
        foreach (var (popup, card) in new (Popup Popup, Border Card)[]
        {
            (ProductMenuPopup, ProductMenuCard),
            (NotificationMenuPopup, NotificationMenuCard),
            (WorkspaceMenuPopup, WorkspaceMenuCard),
            (PinnedSectionMenuPopup, PinnedSectionMenuCard)
        })
        {
            popup.Opened += (_, _) => card.Opacity = 1;
            popup.Closed += (_, _) => card.Opacity = 0;
        }
        UpdatePinGlyphs();
        ProjectSectionMenuCard.DataContext = _viewModel;
        ProjectSectionSubmenuCard.DataContext = _viewModel;
        ProjectSectionSubmenuCard.IsVisible = false;
        WireComboBoxMenus(_mainOverlays);
        ScheduleAccessibleNames();
        ApplyMotionMode();
    }

    internal Popup ProductMenuPopup => Overlay(ref _productMenuPopup, "ProductMenuPopup");
    internal Border ProductMenuCard => Overlay(ref _productMenuCard, "ProductMenuCard");
    internal Popup NotificationMenuPopup => Overlay(ref _notificationMenuPopup, "NotificationMenuPopup");
    internal Border NotificationMenuCard => Overlay(ref _notificationMenuCard, "NotificationMenuCard");
    internal Popup WorkspaceMenuPopup => Overlay(ref _workspaceMenuPopup, "WorkspaceMenuPopup");
    internal Border WorkspaceMenuCard => Overlay(ref _workspaceMenuCard, "WorkspaceMenuCard");
    internal Popup PinnedSectionMenuPopup => Overlay(ref _pinnedSectionMenuPopup, "PinnedSectionMenuPopup");
    internal Border PinnedSectionMenuCard => Overlay(ref _pinnedSectionMenuCard, "PinnedSectionMenuCard");
    internal Popup ComposerMenuPopup => Overlay(ref _composerMenuPopup, "ComposerMenuPopup");
    internal Border ComposerMenuCard => Overlay(ref _composerMenuCard, "ComposerMenuCard");
    internal TextBlock ComposerMenuHeader => Overlay(ref _composerMenuHeader, "ComposerMenuHeader");
    internal StackPanel ComposerMenuItems => Overlay(ref _composerMenuItems, "ComposerMenuItems");
    internal Popup MorePopup => Overlay(ref _morePopup, "MorePopup");
    internal Border MoreMenuCard => Overlay(ref _moreMenuCard, "MoreMenuCard");
    internal Shapes.Path PinProjectGlyph => Overlay(ref _pinProjectGlyph, "PinProjectGlyph");
    internal Shapes.Path PinReviewGlyph => Overlay(ref _pinReviewGlyph, "PinReviewGlyph");

    /// <summary>Inflates the overlays on first use and fails fast when a name is missing.</summary>
    private T Overlay<T>(ref T? field, string name) where T : Control
    {
        EnsureMainOverlays();
        return field ?? throw new InvalidOperationException("overlay missing: " + name);
    }

    /// <summary>Inflated overlay root for tests: window.FindControl cannot see lazily parsed names.</summary>
    internal Views.MainOverlaysView MainOverlays
    {
        get
        {
            EnsureMainOverlays();
            return _mainOverlays!;
        }
    }

    private T Req<T>(string name) where T : Control =>
        _mainOverlays!.FindControl<T>(name) ?? throw new InvalidOperationException("overlay missing: " + name);

    /// <summary>Parses the overlay XAML when the UI thread is idle, after first frame.</summary>
    internal void PrefetchOverlays()
    {
        Dispatcher.UIThread.Post(EnsureMainOverlays, DispatcherPriority.ApplicationIdle);
    }
}
