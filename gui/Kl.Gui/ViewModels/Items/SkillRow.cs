
namespace Kl.Gui.ViewModels;

/// <summary>One skill row on the plugins page.</summary>
public sealed record SkillRow(string Name, string Description, bool IsSystem = false);
