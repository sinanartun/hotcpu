using System.Reflection;
using System.Windows.Forms;
using Xunit;

namespace HotCPU.Tests
{
    /// <summary>The refresh interval and font size sliders on the General page.</summary>
    public class SettingsSliderTests
    {
        private const BindingFlags Private = BindingFlags.Instance | BindingFlags.NonPublic;

        [Theory]
        [InlineData(1000, 14)]
        [InlineData(250, 10)]
        [InlineData(60_000, 16)]
        [InlineData(1300, 11)]  // Between two steps.
        [InlineData(300, 72)]
        public void UntouchedSliders_KeepTheSavedValues(int interval, int fontSize) => OnUiThread(() =>
        {
            var settings = new AppSettings { RefreshIntervalMs = interval, FontSize = fontSize };
            using var form = new SettingsForm(settings, () => { }, new List<HardwareTemps>());
            Save(form);
            Assert.Equal(interval, settings.RefreshIntervalMs);
            Assert.Equal(fontSize, settings.FontSize);
        });

        [Fact]
        public void MovedIntervalSlider_StaysInTheLimits_AndShowsItsValue() => OnUiThread(() =>
        {
            var settings = new AppSettings { RefreshIntervalMs = 1300 };
            using var form = new SettingsForm(settings, () => { }, new List<HardwareTemps>());
            var label = (Label)Field(form, "_refreshIntervalValueLabel");
            Assert.Contains((1.3m).ToString(Localization.LocalizationService.CurrentCulture), label.Text);

            foreach (var (key, expected) in new[]
            {
                (Keys.Right, 1500), (Keys.Left, 1300), (Keys.Left, 1000),
                (Keys.Home, 250), (Keys.Left, 250), (Keys.End, 60_000), (Keys.Right, 60_000),
            })
            {
                var slider = Field(form, "_refreshIntervalTrack");
                slider.GetType().GetMethod("OnKeyDown", Private)!.Invoke(slider, new object[] { new KeyEventArgs(key) });
                Save(form);
                Assert.Equal(expected, settings.RefreshIntervalMs);
                settings.Sanitize();
                Assert.Equal(expected, settings.RefreshIntervalMs);
            }
            Assert.Contains("60", label.Text);
        });

        private static object Field(SettingsForm form, string name) => typeof(SettingsForm).GetField(name, Private)!.GetValue(form)!;

        private static void Save(SettingsForm form) => typeof(SettingsForm).GetMethod("SaveCurrentSettings", Private)!.Invoke(form, null);

        private static void OnUiThread(Action action)
        {
            Exception? failure = null;
            var thread = new Thread(() =>
            {
                try { action(); }
                catch (Exception ex) { failure = ex; }
            });
            thread.SetApartmentState(ApartmentState.STA);
            thread.Start();
            thread.Join();
            if (failure != null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(failure);
        }
    }
}
