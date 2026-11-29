using Kl.Gui.ViewModels;
using Xunit;

namespace Kl.Gui.Tests;

public sealed class RightPanelTabsTests
{
    [Fact]
    public void PanelOpensBrowserHomeByDefault()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.IsTerminalPanelOpen = true;

        var home = Assert.IsType<BrowserTabViewModel>(vm.ActiveRightPanelTab);
        Assert.True(home.IsHome);
        Assert.True(home.IsActive);
        Assert.Single(vm.RightPanelTabs);
        Assert.True(vm.HasTabs);
        Assert.False(vm.HasTerminalTabs);
        Assert.True(vm.IsBrowserTabActive);
        Assert.False(vm.IsTerminalTabActive);
    }

    [Fact]
    public void BrowserAndTerminalTabsCoexist()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.IsTerminalPanelOpen = true;
        var home = Assert.IsType<BrowserTabViewModel>(vm.ActiveRightPanelTab);

        var terminal = vm.OpenTerminalTab();
        Assert.Equal(2, vm.RightPanelTabs.Count);
        Assert.Same(terminal, vm.ActiveRightPanelTab);
        Assert.Same(terminal, vm.ActiveTerminalTab);
        Assert.True(vm.IsTerminalTabActive);
        Assert.True(vm.HasTerminalTabs);
        Assert.False(home.IsActive);

        vm.ActivateRightPanelTab(home);
        Assert.Same(home, vm.ActiveRightPanelTab);
        Assert.True(home.IsActive);
        Assert.False(terminal.IsActive);
        Assert.True(vm.IsBrowserTabActive);

        vm.CloseRightPanelTab(home);
        Assert.Single(vm.RightPanelTabs);
        Assert.Same(terminal, vm.ActiveRightPanelTab);
        Assert.True(vm.IsTerminalPanelOpen);
    }

    [Fact]
    public void ClosingLastTabClosesPanel()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.IsTerminalPanelOpen = true;
        var only = Assert.IsType<BrowserTabViewModel>(vm.ActiveRightPanelTab);

        vm.CloseRightPanelTab(only);

        Assert.Empty(vm.RightPanelTabs);
        Assert.Null(vm.ActiveRightPanelTab);
        Assert.False(vm.IsTerminalPanelOpen);
    }

    [Fact]
    public void RightPanelTogglePersistsRightPositionAndKeepsTabs()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.ToggleRightPanel();
        Assert.True(vm.IsTerminalPanelOpen);
        Assert.True(vm.IsTerminalRight);
        var home = Assert.IsType<BrowserTabViewModel>(vm.ActiveRightPanelTab);
        Assert.Single(vm.RightPanelTabs);
        Assert.Equal("right", store.Load().TerminalPosition);

        vm.ToggleRightPanel();
        Assert.False(vm.IsTerminalPanelOpen);
        Assert.Single(vm.RightPanelTabs);

        vm.ToggleRightPanel();
        Assert.True(vm.IsTerminalPanelOpen);
        Assert.Single(vm.RightPanelTabs);
        Assert.Same(home, vm.ActiveRightPanelTab);
    }

    [Fact]
    public void ActiveTabShellUpdatesDefaultAndNewTabs()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.IsTerminalPanelOpen = true;
        vm.OpenTerminalTab();
        var tab = Assert.IsType<TerminalTabViewModel>(vm.ActiveTerminalTab);

        vm.SetActiveTerminalShell("git-bash");

        Assert.Equal("git-bash", tab.Shell);
        Assert.Equal(2, vm.TerminalShellIndex);
        Assert.Equal("git-bash", vm.TerminalShell);
        Assert.Equal("git-bash", store.Load().TerminalShell);

        var next = vm.OpenTerminalTab();
        Assert.Equal("git-bash", next.Shell);
    }

    [Fact]
    public void PanelToggleTracksPageAndState()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        Assert.True(vm.ShowChatPanelToggle);
        vm.IsTerminalPanelOpen = true;
        Assert.True(vm.ShowChatPanelToggle);

        vm.IsTerminalPanelOpen = false;
        vm.OpenSettings();
        Assert.False(vm.ShowChatPanelToggle);
        vm.CloseSettings();
        vm.Navigate(AppSection.Plugins);
        Assert.False(vm.ShowChatPanelToggle);
        vm.Navigate(AppSection.Chat);
        Assert.True(vm.ShowChatPanelToggle);
    }

    [Fact]
    public void RightPanelToggleClosesFromBottomPosition()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        vm.SetTerminalPosition("bottom");
        vm.IsTerminalPanelOpen = true;

        vm.ToggleRightPanel();

        Assert.False(vm.IsTerminalPanelOpen);
        Assert.True(vm.IsTerminalBottom);
    }
}
