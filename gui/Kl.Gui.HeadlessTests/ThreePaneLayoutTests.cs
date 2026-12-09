using Kl.Gui.Services;
using Xunit;

namespace Kl.Gui.HeadlessTests;

/// <summary>Pure-math tests for the three-pane layout model.</summary>
public sealed class ThreePaneLayoutTests
{
    private const double Base = 1600;
    private const double Gutter = ThreePaneLayout.ChatPageEndMargin
        + ThreePaneLayout.TerminalSplitterHitSize + ThreePaneLayout.ChatMinWidth;

    [Fact]
    public void ClosedPanelKeepsSavedSidebar()
    {
        var (left, panel) = ThreePaneLayout.Squeeze(Base, true, 300, panelOpen: false, panelPriority: false, 0);
        Assert.Equal(300, left);
        Assert.Equal(0, panel);
    }

    [Fact]
    public void OpenPanelWithoutPriorityKeepsSidebarAndTakesTheRest()
    {
        var (_, panel) = ThreePaneLayout.Squeeze(Base, true, 300, panelOpen: true, panelPriority: false, 500);
        Assert.Equal(500, panel);
        Assert.True(panel + 300 + Gutter <= Base + 0.01);
    }

    [Fact]
    public void PriorityPanelKeepsSidebarWhenThereIsRoom()
    {
        var (left, panel) = ThreePaneLayout.Squeeze(Base, true, 300, panelOpen: true, panelPriority: true, 600);
        Assert.Equal(300, left);
        Assert.Equal(600, panel);
    }

    [Fact]
    public void PriorityPanelSqueezesTheSidebarBeforeThePanel()
    {
        var (left, panel) = ThreePaneLayout.Squeeze(1200, true, 300, panelOpen: true, panelPriority: true, 600);
        Assert.Equal(ThreePaneLayout.SidebarMinWidth, left);
        Assert.Equal(1200 - ThreePaneLayout.SidebarMinWidth - Gutter, panel);
    }

    [Fact]
    public void PriorityPanelNeverSqueezesBelowSidebarMinimum()
    {
        var (left, panel) = ThreePaneLayout.Squeeze(600, true, 300, panelOpen: true, panelPriority: true, 500);
        Assert.Equal(ThreePaneLayout.SidebarMinWidth, left);
        Assert.Equal(Math.Max(0, 600 - ThreePaneLayout.SidebarMinWidth - Gutter), panel);
    }

    [Fact]
    public void HiddenSidebarGivesThePanelEverything()
    {
        var (left, panel) = ThreePaneLayout.Squeeze(Base, false, 0, panelOpen: true, panelPriority: true, 600);
        Assert.Equal(0, left);
        Assert.Equal(600, panel);
    }

    [Fact]
    public void SidebarExtentFollowsOwnership()
    {
        Assert.Equal(0, ThreePaneLayout.SidebarExtent(false, 300, 120, sidebarInteraction: true));
        Assert.Equal(150, ThreePaneLayout.SidebarExtent(true, 300, 150, sidebarInteraction: true));
        Assert.Equal(300, ThreePaneLayout.SidebarExtent(true, 300, 150, sidebarInteraction: false));
        Assert.Equal(ThreePaneLayout.SidebarMinWidth, ThreePaneLayout.SidebarExtent(true, 100, 100, false));
    }

    [Theory]
    [InlineData(true, false, 0, true)]
    [InlineData(false, true, 0, true)]
    [InlineData(false, false, 30, true)]
    [InlineData(false, false, 0, false)]
    [InlineData(false, false, 0.3, false)]
    public void PanelVisibilityCoversAnimationAndStaleExtent(
        bool open, bool animating, double extent, bool expected) =>
        Assert.Equal(expected, ThreePaneLayout.IsPanelVisible(open, animating, extent));
}