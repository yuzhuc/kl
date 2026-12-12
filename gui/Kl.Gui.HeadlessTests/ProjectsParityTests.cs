using System;
using Kl.Gui.ViewModels;

namespace Kl.Gui.HeadlessTests;

public sealed class ProjectsParityTests
{
    [Fact]
    public void NoStandaloneProjectsSection()
    {
        Assert.DoesNotContain("Projects", Enum.GetNames<AppSection>());
    }
}