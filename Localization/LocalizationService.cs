using System.Globalization;
using System.Resources;

namespace HotCPU.Localization
{
    internal static class LocalizationService
    {
        private static readonly ResourceManager ResourceManager = new("HotCPU.Resources.Strings", typeof(LocalizationService).Assembly);

        /// <summary>
        /// Languages the app is translated into, in the order the settings list shows them.
        /// Every entry except English needs a Resources/Strings.{code}.resx file.
        /// </summary>
        internal static readonly string[] SupportedCultures =
        {
            "en-US", // English
            "zh-CN", // Chinese (Simplified)
            "zh-TW", // Chinese (Traditional)
            "es-ES", // Spanish
            "hi-IN", // Hindi
            "ar-SA", // Arabic
            "bn-BD", // Bengali
            "pt-BR", // Portuguese
            "ru-RU", // Russian
            "ja-JP", // Japanese
            "pa-IN", // Punjabi
            "de-DE", // German
            "fr-FR", // French
            "ur-PK", // Urdu
            "id-ID", // Indonesian
            "vi-VN", // Vietnamese
            "ko-KR", // Korean
            "it-IT", // Italian
            "tr-TR", // Turkish
            "ta-IN", // Tamil
            "te-IN", // Telugu
            "mr-IN", // Marathi
            "fa-IR", // Persian
            "sw-KE", // Swahili
            "nl-NL", // Dutch
            "pl-PL", // Polish
            "uk-UA", // Ukrainian
            "cs-CZ", // Czech
            "sv-SE"  // Swedish
        };

        private static CultureInfo _currentCulture = CultureInfo.CurrentUICulture;
        private static CultureInfo _resourceCulture = ResolveResourceCulture(_currentCulture);

        public static CultureInfo CurrentCulture => _currentCulture;

        public static void SetCulture(CultureInfo culture)
        {
            _currentCulture = culture ?? CultureInfo.CurrentUICulture;
            _resourceCulture = ResolveResourceCulture(_currentCulture);
        }

        /// <summary>
        /// Picks the translation for a culture. The resource files are region specific, so
        /// without this a regional variant such as de-AT or es-MX would show English.
        /// </summary>
        internal static CultureInfo ResolveResourceCulture(CultureInfo culture)
        {
            foreach (var code in SupportedCultures)
            {
                if (string.Equals(code, culture.Name, StringComparison.OrdinalIgnoreCase))
                {
                    return culture;
                }
            }

            var language = culture.TwoLetterISOLanguageName;
            if (language == "zh")
            {
                bool traditional = culture.Name.Contains("Hant", StringComparison.OrdinalIgnoreCase)
                    || culture.Name.EndsWith("-HK", StringComparison.OrdinalIgnoreCase)
                    || culture.Name.EndsWith("-MO", StringComparison.OrdinalIgnoreCase);
                return CultureInfo.GetCultureInfo(traditional ? "zh-TW" : "zh-CN");
            }

            foreach (var code in SupportedCultures)
            {
                if (code.StartsWith(language + "-", StringComparison.OrdinalIgnoreCase))
                {
                    return CultureInfo.GetCultureInfo(code);
                }
            }

            return culture;
        }

        public static string GetString(string key)
        {
            if (string.IsNullOrEmpty(key))
            {
                return string.Empty;
            }

            // Try to get the string for the explicitly set culture
            var result = ResourceManager.GetString(key, _resourceCulture);
            
            // If not found and we're looking for English, use invariant culture (default .resx)
            if (result == null && _currentCulture.TwoLetterISOLanguageName == "en")
            {
                result = ResourceManager.GetString(key, CultureInfo.InvariantCulture);
            }
            
            return result ?? key;
        }

        public static string Format(string key, params object[] args)
        {
            var format = GetString(key);
            return string.Format(_currentCulture, format, args);
        }
    }
}
