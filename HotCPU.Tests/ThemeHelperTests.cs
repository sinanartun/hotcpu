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

        [Fact]
        public void AllConcreteThemes_MeetMinimumTextAndDimTextContrast()
        {
            var failures = new List<string>();
            foreach (var t in ThemeHelper.ConcreteThemes)
            {
                void Check(string pair, System.Drawing.Color fg, System.Drawing.Color bg, double min)
                {
                    double ratio = ThemeHelper.GetContrastRatio(fg, bg);
                    if (ratio < min)
                        failures.Add($"{t.Id}: {pair} = {ratio:0.00}:1 (< {min:0.0}:1)");
                }

                Check("Text/Background", t.Text, t.Background, 4.5);
                Check("Text/Surface", t.Text, t.Surface, 4.5);
                Check("Text/Header", t.Text, t.Header, 4.5);
                Check("Text/NavBackground", t.Text, t.NavBackground, 4.5);
                Check("Text/Selection", t.Text, t.Selection, 4.5);
                Check("DimText/Background", t.DimText, t.Background, 4.0);
                Check("DimText/Surface", t.DimText, t.Surface, 3.8);
                Check("DimText/NavBackground", t.DimText, t.NavBackground, 4.0);
                Check("Accent/Background", t.Accent, t.Background, 3.0);
                Check("Accent/Surface", t.Accent, t.Surface, 3.0);
                Check("WarningText/Surface", t.WarningText, t.Surface, 3.8);
            }

            Assert.True(failures.Count == 0, string.Join("\n", failures));
        }

        [Fact]
        public void MainButton_IsReadableInEveryTheme()
        {
            foreach (var theme in ThemeHelper.ConcreteThemes)
            {
                var (fill, hover, _, text) = ThemeHelper.GetMainButtonColors(theme);
                foreach (var (background, least) in new[] { (fill, 7.0), (hover, 4.5) })
                {
                    double ratio = ThemeHelper.GetContrastRatio(text, background);
                    Assert.True(ratio >= least, $"{theme.Id} main button contrast too low: {ratio:0.00}:1");
                }
            }
        }

        [Fact]
        public void GetReadableBadgeColors_AlwaysAchievesHighContrast()
        {
            var testAccents = new[]
            {
                System.Drawing.Color.FromArgb(74, 222, 128),
                System.Drawing.Color.FromArgb(56, 189, 248),
                System.Drawing.Color.FromArgb(255, 184, 77),
                System.Drawing.Color.FromArgb(248, 113, 113),
            };

            foreach (var theme in ThemeHelper.ConcreteThemes)
            {
                foreach (var accent in testAccents)
                {
                    var (fill, _, text) = ThemeHelper.GetReadableBadgeColors(accent, theme);
                    double ratio = ThemeHelper.GetContrastRatio(text, fill);
                    Assert.True(ratio >= 4.5, $"{theme.Id} badge contrast too low: {ratio:0.00}:1");
                }
            }
        }
    }
}
