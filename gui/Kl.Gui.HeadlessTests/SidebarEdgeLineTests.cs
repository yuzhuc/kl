using Avalonia.Controls;
using Avalonia.Threading;
using Kl.Gui.Tests;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class SidebarEdgeLineTests
{
    private readonly AvaloniaFixture _avalonia;

    public SidebarEdgeLineTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Fact]
    public void RightPanelEdgeLineStaysHiddenAfterSidebarToggle() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetSidebarVisible(true);
        vm.SetReduceMotionMode("on");
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var line = window.FindControl<Border>("TerminalSplitterLine")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;

        vm.SetSidebarVisible(false);
        Dispatcher.UIThread.RunJobs();
        vm.SetSidebarVisible(true);
        Dispatcher.UIThread.RunJobs();
        vm.SetSidebarVisible(false);
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        window.Hide();
        Dispatcher.UIThread.RunJobs();
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();

        Assert.False(vm.IsTerminalPanelOpen);
        Assert.DoesNotContain("panel-open", splitter.Classes);
        Assert.False(line.IsVisible);
        Assert.Equal(Avalonia.Media.Colors.Transparent, ((Avalonia.Media.ISolidColorBrush)line.Background!).Color);
        Assert.Equal(0, panel.BorderThickness.Left);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Theory]
    [InlineData("on")]
    [InlineData("off")]
    public void SidebarEdgeLineDisappearsWhenHidden(string reduceMotion) => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetSidebarVisible(true);
        vm.SetReduceMotionMode(reduceMotion);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        var sidebar = window.FindControl<Border>("SidebarPanelBorder")!;

        Assert.Equal(1, sidebar.BorderThickness.Right);

        vm.SetSidebarVisible(false);
        PumpUntil(() => sidebar.Width <= 0.1 && sidebar.BorderThickness.Right == 0);
        Assert.Equal(0, sidebar.BorderThickness.Right);

        vm.SetSidebarVisible(true);
        PumpUntil(() => sidebar.Width > 0.1 && sidebar.BorderThickness.Right == 1);
        Assert.Equal(1, sidebar.BorderThickness.Right);

        window.Close();
        Dispatcher.UIThread.RunJobs();

        static void PumpUntil(Func<bool> condition)
        {
            var deadline = DateTime.UtcNow + TimeSpan.FromSeconds(5);
            while (!condition() && DateTime.UtcNow < deadline)
            {
                Thread.Sleep(20);
                Dispatcher.UIThread.RunJobs();
            }
            Assert.True(condition());
        }
    });
}
