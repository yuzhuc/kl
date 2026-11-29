using Kl.Client;
using Kl.Gui.Services;
using Kl.Gui.ViewModels;
using Xunit;

namespace Kl.Gui.Tests;

public sealed class SessionTabsTests
{
    private static MainWindowViewModel Create(
        TempDirectory temp,
        StateStore store,
        FakeCoreSessionService core,
        params string[] titles)
    {
        TestData.Seed(store, temp.Path, titles
            .Select((title, index) => TestData.StoredSession($"sess-{index + 1}", title))
            .ToArray());
        core.Snapshot = new CoreCatalogSnapshot(
            true,
            string.Empty,
            "test-core",
            1,
            "fake",
            "fake-model",
            ["fake-model"],
            true,
            titles
                .Select((title, index) => TestData.Summary($"sess-{index + 1}", temp.Path, title))
                .ToArray());
        return TestData.CreateViewModel(temp, store, core);
    }

    [Fact]
    public async Task OpeningSessionsAddsAndSelectsTabs()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "第一", "第二");
        var sessions = vm.Workspaces[0].Sessions.ToList();

        Assert.Equal(["sess-1", "sess-2"], vm.SessionTabs.Select(tab => tab.Id));
        Assert.All(vm.SessionTabs, tab => Assert.False(tab.IsSelected));
        await vm.ActivateSessionTabAsync(sessions[0]);

        var first = vm.SessionTabs.Single(tab => tab.Id == "sess-1");
        Assert.Same(sessions[0], first);
        Assert.True(first.IsSelected);
        Assert.Equal(2, vm.SessionTabs.Count);

        await vm.OpenSessionAsync(sessions[1]);

        Assert.Equal(2, vm.SessionTabs.Count);
        Assert.False(sessions[0].IsSelected);
        Assert.True(sessions[1].IsSelected);
    }

    [Fact]
    public async Task ActivatingATabSwitchesTheSession()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "第一", "第二");
        var sessions = vm.Workspaces[0].Sessions.ToList();
        await vm.OpenSessionAsync(sessions[0]);
        await vm.OpenSessionAsync(sessions[1]);

        await vm.ActivateSessionTabAsync(sessions[0]);

        Assert.True(sessions[0].IsSelected);
        Assert.False(sessions[1].IsSelected);
        Assert.Equal(2, vm.SessionTabs.Count);
    }

    [Fact]
    public async Task ClosingAStartupLauncherKeepsTheDraft()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var core = new FakeCoreSessionService();
        TestData.Seed(store, temp.Path, TestData.StoredSession("saved", "已保存"));
        core.Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1,
            "fake", "fake-model", ["fake-model"], true,
            [TestData.Summary("saved", temp.Path, "已保存")]);
        var vm = TestData.CreateViewModel(temp, store, core);
        vm.Composer = "启动草稿";

        await vm.CloseSessionTabAsync(Assert.Single(vm.SessionTabs));

        Assert.Empty(vm.SessionTabs);
        Assert.Equal("启动草稿", vm.Composer);
        Assert.Null(vm.ActiveSessionItem);
        Assert.Empty(core.OpenRequests);
    }

    [Fact]
    public async Task ClosingAllTabsKeepsThemClosedAcrossCoreRefreshes()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var core = new FakeCoreSessionService();
        TestData.Seed(store, temp.Path, TestData.StoredSession("saved", "已保存"));
        core.Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1,
            "fake", "fake-model", ["fake-model"], true,
            [TestData.Summary("saved", temp.Path, "已保存")]);
        var vm = TestData.CreateViewModel(temp, store, core);
        await vm.CloseSessionTabAsync(Assert.Single(vm.SessionTabs));

        await vm.TestConnectionAsync();
        Assert.Empty(vm.SessionTabs);

        core.Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1,
            "fake", "fake-model", ["fake-model"], true,
            [TestData.Summary("saved", temp.Path, "已保存"),
             TestData.Summary("new-in-core", temp.Path, "新记录")]);
        await vm.TestConnectionAsync();

        Assert.Empty(vm.SessionTabs);
        Assert.Contains(vm.Workspaces[0].Sessions, item => item.Id == "new-in-core");
    }

    [Fact]
    public async Task CoreRefreshRemapsStartupTabsAndDropsDeletedSessions()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path,
            TestData.StoredSession("keep", "保留"),
            TestData.StoredSession("remove", "移除"));
        var core = new FakeCoreSessionService
        {
            Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1,
                "fake", "fake-model", ["fake-model"], true,
                [TestData.Summary("keep", temp.Path, "保留"),
                 TestData.Summary("remove", temp.Path, "移除")])
        };
        var vm = TestData.CreateViewModel(temp, store, core);
        var old = vm.SessionTabs.Single(tab => tab.Id == "keep");

        core.Snapshot = new CoreCatalogSnapshot(true, string.Empty, "test-core", 1,
            "fake", "fake-model", ["fake-model"], true,
            [TestData.Summary("keep", temp.Path, "保留")]);
        await vm.TestConnectionAsync();

        var kept = Assert.Single(vm.SessionTabs);
        Assert.Equal("keep", kept.Id);
        Assert.NotSame(old, kept);
        Assert.Same(kept, vm.Workspaces[0].Sessions.Single(item => item.Id == "keep"));
    }

    [Fact]
    public async Task ClosingTheLastTabStartsANewDraft()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "唯一");
        var session = Assert.Single(vm.Workspaces[0].Sessions);
        await vm.OpenSessionAsync(session);

        await vm.CloseSessionTabAsync(session);

        Assert.Empty(vm.SessionTabs);
        Assert.False(vm.HasSessionTabs);
        Assert.Null(vm.ActiveSessionItem);
        Assert.Empty(vm.Messages);
    }

    [Fact]
    public async Task ClosingTheActiveTabOpensItsNeighbour()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "第一", "第二");
        var sessions = vm.Workspaces[0].Sessions.ToList();
        await vm.OpenSessionAsync(sessions[0]);
        await vm.OpenSessionAsync(sessions[1]);

        await vm.CloseSessionTabAsync(sessions[1]);

        var remaining = Assert.Single(vm.SessionTabs);
        Assert.Same(sessions[0], remaining);
        Assert.True(sessions[0].IsSelected);
    }

    [Fact]
    public async Task ACoreSnapshotRefreshKeepsOpenTabs()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "第一", "第二");
        var sessions = vm.Workspaces[0].Sessions.ToList();
        await vm.OpenSessionAsync(sessions[0]);
        await vm.OpenSessionAsync(sessions[1]);

        await vm.TestConnectionAsync();

        Assert.Equal(2, vm.SessionTabs.Count);
        Assert.All(vm.SessionTabs, tab => Assert.Contains(tab, vm.Workspaces[0].Sessions));
        Assert.Equal("sess-2", Assert.Single(vm.SessionTabs, tab => tab.IsSelected).Id);
    }

    [Fact]
    public async Task DeletingASessionRemovesItsTab()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        var vm = Create(temp, store, new FakeCoreSessionService(), "要删除");
        var session = Assert.Single(vm.Workspaces[0].Sessions);
        await vm.OpenSessionAsync(session);

        vm.BeginDelete(session);
        vm.ConfirmDelete();

        Assert.Empty(vm.SessionTabs);
        Assert.Null(vm.ActiveSessionItem);
    }
}
