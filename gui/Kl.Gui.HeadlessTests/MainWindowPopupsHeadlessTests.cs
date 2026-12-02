using Avalonia.Threading;
using Kl.Gui;
using Kl.Gui.Tests;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class MainWindowPopupsHeadlessTests
{
    private readonly AvaloniaFixture _avalonia;

    public MainWindowPopupsHeadlessTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Fact]
    public void MovedPopupsInflateAndOpenOnDemand() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var window = new MainWindow(vm);

        window.Show();
        Dispatcher.UIThread.RunJobs();
        window.EnsureMainOverlays();
        Dispatcher.UIThread.RunJobs();

        var popups = new[]
        {
            window.ProductMenuPopup,
            window.NotificationMenuPopup,
            window.WorkspaceMenuPopup,
            window.PinnedSectionMenuPopup,
            window.ComposerMenuPopup,
            window.MorePopup
        };
        Assert.All(popups, popup => Assert.NotNull(popup));
        Assert.NotNull(window.ProductMenuCard);
        Assert.NotNull(window.ComposerMenuHeader);
        Assert.NotNull(window.ComposerMenuItems);
        Assert.NotNull(window.MoreMenuCard);
        Assert.NotNull(window.PinProjectGlyph);
        Assert.NotNull(window.PinReviewGlyph);

        foreach (var popup in popups)
        {
            window.TogglePopup(popup);
            Dispatcher.UIThread.RunJobs();
            Assert.True(popup.IsOpen);
            window.ClosePopup(popup);
        }
        Thread.Sleep(400);
        Dispatcher.UIThread.RunJobs();
        Assert.All(popups, popup => Assert.False(popup.IsOpen));

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
}
