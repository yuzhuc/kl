using Avalonia;

namespace Kl.Gui.Services;

/// <summary>
/// Single source of truth for the three-pane widths. Given the window state it
/// computes the sidebar and right-panel widths and the panel's visibility; the
/// window renders the result and animations tween the saved inputs. Replaces
/// the previously duplicated math in squeeze/reapply/sync code paths.
/// </summary>
internal readonly record struct ThreePaneLayout(double SidebarWidth, double PanelWidth, bool PanelVisible)
{
    public const double SidebarMinWidth = 238;
    public const double SidebarMaxWidth = 468;
    public const double ChatMinWidth = 352;
    public const double ChatPageEndMargin = 3;
    public const double TerminalSplitterHitSize = 12;
    public const double PanelVisibleExtent = 0.5;

    /// <summary>The saved sidebar width, clamped to the draggable range.</summary>
    public static double ClampedSidebar(double sidebarWidth) =>
        Math.Clamp(sidebarWidth, SidebarMinWidth, SidebarMaxWidth);

    /// <summary>
    /// Sidebar width when the model owns it; during a sidebar drag or animation
    /// the rendered width is the interaction's own and is passed back unchanged.
    /// </summary>
    public static double SidebarExtent(
        bool sidebarVisible, double sidebarSavedWidth, double sidebarRenderedWidth, bool sidebarInteraction)
    {
        if (!sidebarVisible)
        {
            return 0;
        }

        return sidebarInteraction
            ? Math.Clamp(sidebarRenderedWidth, 0, SidebarMaxWidth)
            : Math.Clamp(sidebarSavedWidth, SidebarMinWidth, SidebarMaxWidth);
    }

    /// <summary>
    /// Right-panel width given the sidebar width it has to fit next to the
    /// reserved chat column. The panel-priority variant shrinks a visible
    /// sidebar visually to make room instead of shrinking the panel.
    /// </summary>
    public static (double SidebarWidth, double PanelWidth) Squeeze(
        double paneBaseWidth,
        bool sidebarVisible,
        double sidebarWidth,
        bool panelOpen,
        bool panelPriority,
        double requestedPanelWidth)
    {
        var gutter = ChatPageEndMargin + TerminalSplitterHitSize + ChatMinWidth;
        if (!panelOpen || paneBaseWidth <= 0)
        {
            return (sidebarWidth, 0);
        }

        if (panelPriority && sidebarVisible)
        {
            var savedLeft = Math.Clamp(sidebarWidth, SidebarMinWidth, SidebarMaxWidth);
            sidebarWidth = Math.Clamp(
                Math.Min(savedLeft, paneBaseWidth - requestedPanelWidth - gutter),
                SidebarMinWidth, savedLeft);
        }

        return (sidebarWidth, Math.Min(requestedPanelWidth, Math.Max(0, paneBaseWidth - sidebarWidth - gutter)));
    }

    /// <summary>A closing panel stays visible mid-animation or until its extent settles.</summary>
    public static bool IsPanelVisible(bool panelOpen, bool panelAnimating, double panelRenderedExtent) =>
        panelOpen || panelAnimating || panelRenderedExtent > PanelVisibleExtent;
}


/// <summary>Pointer-anchored state for one panel splitter gesture.</summary>
internal sealed class PanelDragSession
{
    public double StartExtent;
    public Point StartPoint;
    public double? Intent;
}