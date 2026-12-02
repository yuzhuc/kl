
namespace Kl.Gui.ViewModels;

/// <summary>One finding rendered on the code-review settings page.</summary>
public sealed record ReviewFindingRow(
    string Severity,
    string Location,
    string Rule,
    string Evidence,
    string Recommendation)
{
    public bool IsHigh => Severity is "critical" or "high";
}
