using System.Diagnostics;

namespace Kl.Gui.Services;

/// <summary>Shared cubic ease-out tween for the hand-rolled layout animations.</summary>
internal static class Tween
{
    public static async Task RunAsync(
        double from,
        double to,
        int durationMilliseconds,
        Action<double> apply,
        CancellationToken token)
    {
        var stopwatch = Stopwatch.StartNew();
        while (true)
        {
            var progress = Math.Min(1, stopwatch.Elapsed.TotalMilliseconds / durationMilliseconds);
            var eased = 1 - Math.Pow(1 - progress, 3);
            apply(from + ((to - from) * eased));
            if (progress >= 1)
            {
                return;
            }

            await Task.Delay(10, token);
        }
    }
}