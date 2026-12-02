
namespace Kl.Gui.ViewModels;

/// <summary>A follow-up prompt waiting for the current turn to finish.</summary>
public sealed record QueuedTurn(string Prompt, IReadOnlyList<AttachmentItemViewModel> Attachments);
