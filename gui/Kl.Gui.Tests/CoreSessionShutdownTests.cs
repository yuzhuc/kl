using Kl.Client;
using Kl.Gui.Services;

namespace Kl.Gui.Tests;

public sealed class CoreSessionShutdownTests
{
    [Fact]
    public async Task DoubleDisposeThenCloseDoesNotThrow()
    {
        var service = new CoreSessionService(new KlClientOptions());
        await service.DisposeAsync();
        await service.DisposeAsync();
        await service.CloseSessionAsync();
    }

    [Fact]
    public async Task ConcurrentCloseAndDisposeDoesNotThrow()
    {
        var service = new CoreSessionService(new KlClientOptions());
        var tasks = new Task[8];
        for (var i = 0; i < 4; i++)
        {
            tasks[i * 2] = service.CloseSessionAsync();
            tasks[i * 2 + 1] = service.DisposeAsync().AsTask();
        }
        await Task.WhenAll(tasks);
    }
}
