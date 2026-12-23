using System.Collections;
using System.Globalization;
using System.Resources;
using HotCPU.Localization;
using Xunit;

namespace HotCPU.Tests
{
    public class LocalizationTests
    {
        private static readonly ResourceManager Resources = new("HotCPU.Resources.Strings", typeof(LocalizationService).Assembly);

        private static readonly string[] EnglishBenchmarkWindow = { "hi-IN", "bn-BD", "pa-IN", "ta-IN", "te-IN", "mr-IN" };

        public static IEnumerable<object[]> TranslatedCultures =>
            LocalizationService.SupportedCultures.Where(c => c != "en-US").Select(c => new object[] { c });

        private static Dictionary<string, string> Load(CultureInfo culture)
        {
            var set = Resources.GetResourceSet(culture, createIfNotExists: true, tryParents: false);
            Assert.NotNull(set);
            return set!.Cast<DictionaryEntry>().ToDictionary(e => (string)e.Key, e => (string)e.Value!);
        }

        [Theory]
        [MemberData(nameof(TranslatedCultures))]
        public void EveryListedLanguage_HasEveryText(string code)
        {
            var english = Load(CultureInfo.InvariantCulture);
            var translated = Load(CultureInfo.GetCultureInfo(code));

            // The benchmark window cannot draw these scripts, so it stays English for them.
            var expected = english.Keys.Where(k => !k.StartsWith("BenchWin_") || !EnglishBenchmarkWindow.Contains(code));
            Assert.Equal(expected.OrderBy(k => k), translated.Keys.OrderBy(k => k));
            Assert.All(translated, entry => Assert.False(string.IsNullOrWhiteSpace(entry.Value), entry.Key));
            Assert.NotEqual(english["Common_Save"], translated["Common_Save"]);
            Assert.NotEqual(english["SettingsForm_General_Theme_Dark"], translated["SettingsForm_General_Theme_Dark"]);
            Assert.Equal("{0} ({1}°C)", translated["SensorItem_Format"]);

            // SaveFileDialog throws on a malformed filter.
            var filter = translated["SettingsForm_Logging_BrowseFilter"].Split('|');
            Assert.Equal(6, filter.Length);
            Assert.Equal(new[] { "*.csv", "*.json", "*.txt" }, new[] { filter[1], filter[3], filter[5] });
        }

        [Theory]
        [InlineData("de-AT", "de-DE")]
        [InlineData("es-MX", "es-ES")]
        [InlineData("pt-PT", "pt-BR")]
        [InlineData("nl-BE", "nl-NL")]
        [InlineData("zh-HK", "zh-TW")]
        [InlineData("zh-Hant", "zh-TW")]
        [InlineData("zh-SG", "zh-CN")]
        [InlineData("sv-SE", "sv-SE")]
        [InlineData("fi-FI", "fi-FI")]
        public void ResolveResourceCulture_FindsTheTranslationForRegionalVariants(string culture, string expected)
        {
            Assert.Equal(expected, LocalizationService.ResolveResourceCulture(CultureInfo.GetCultureInfo(culture)).Name);
        }
    }
}
