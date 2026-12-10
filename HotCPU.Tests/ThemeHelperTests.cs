using System.Collections.Generic;
using HotCPU.Helpers;
using Xunit;

namespace HotCPU.Tests
{
    public class ThemeHelperTests
    {
        [Theory]
        [InlineData("Dark", "Dark", true, false)]
        [InlineData("Light", "Light", false, false)]
        [InlineData("Jade", "Jade", true, true)]
        [InlineData("Aurora", "Aurora", true, true)]
        [InlineData("Sunset", "Sunset", true, true)]
        [InlineData("Ocean", "Ocean", true, true)]
        [InlineData("Nord", "Nord", true, false)]
        [InlineData("Cyberpunk", "Cyberpunk", true, false)]
        [InlineData("Dracula", "Dracula", true, false)]
        [InlineData("Emerald", "Emerald", true, false)]
        [InlineData("Catppuccin", "Catppuccin", true, false)]
        [InlineData("jade", "Jade", true, true)]
        [InlineData("CYBERPUNK", "Cyberpunk", true, false)]
        public void GetThemeById_ResolvesNamedThemesCaseInsensitively(
            string inputId,
            string expectedId,
            bool expectedIsDark,
            bool expectedHasGradient)
        {
            var theme = ThemeHelper.GetThemeById(inputId);
            Assert.Equal(expectedId, theme.Id);
            Assert.Equal(expectedIsDark, theme.IsDark);
            Assert.Equal(expectedHasGradient, theme.HasGradient);
        }

        [Fact]
        public void GetTheme_UnknownId_FallsBackCleanly()
        {
            var settings = new AppSettings { ThemeMode = "NonExistentTheme" };
            var theme = ThemeHelper.GetTheme(settings);
            Assert.True(theme.Id == "Dark" || theme.Id == "Light");
        }

        [Fact]
        public void GetNextThemeId_CyclesThroughAllSelectableThemesAndWrapsAround()
        {
            var visited = new List<string>();
            string current = ThemeHelper.SelectableThemeIds[0];

            for (int i = 0; i < ThemeHelper.SelectableThemeIds.Count; i++)
            {
                visited.Add(current);
                current = ThemeHelper.GetNextThemeId(current);
            }

            Assert.Equal(ThemeHelper.SelectableThemeIds.Count, visited.Count);
            Assert.Equal(ThemeHelper.SelectableThemeIds[0], current);
        }

        [Fact]
        public void ConcreteThemes_HaveDistinctBackgroundOrAccentColors()
        {
            var accents = new HashSet<int>();
            foreach (var theme in ThemeHelper.ConcreteThemes)
            {
                Assert.False(string.IsNullOrWhiteSpace(theme.Id));
                Assert.False(string.IsNullOrWhiteSpace(theme.DisplayName));
                accents.Add(theme.Accent.ToArgb());
            }

            Assert.Equal(ThemeHelper.ConcreteThemes.Count, accents.Count);
        }
    }
}
