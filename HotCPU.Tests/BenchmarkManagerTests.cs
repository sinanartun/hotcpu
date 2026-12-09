using Xunit;

namespace HotCPU.Tests
{
    public class BenchmarkManagerTests
    {
        [Fact]
        public void BuildArgs_IncludesAppVersionAndOutput()
        {
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "",
                BenchmarkDisplayName = "",
            };

            string args = BenchmarkManager.BuildArgs(settings);

            Assert.Contains("--app-version", args);
            Assert.Contains("--output", args);
            Assert.Contains("benchmark-last-result.json", args);
            Assert.DoesNotContain("--upload-url", args);
            Assert.DoesNotContain("--display-name", args);
        }

        [Fact]
        public void BuildArgs_IncludesUploadUrlAndDisplayNameWhenSet()
        {
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "https://example.com/api/bench",
                BenchmarkDisplayName = "Tester",
            };

            string args = BenchmarkManager.BuildArgs(settings);

            Assert.Contains("--upload-url", args);
            Assert.Contains("https://example.com/api/bench", args);
            Assert.Contains("--display-name", args);
            Assert.Contains("Tester", args);
        }

        [Fact]
        public void BuildArgList_KeepsHostileDisplayNameAsOneValue()
        {
            // A name ending in a backslash or containing quotes used to break the
            // hand-built quoting and could inject e.g. --upload-url.
            const string hostile = "x\\\" --upload-url \"https://evil.example\\";
            var settings = new AppSettings
            {
                BenchmarkUploadUrl = "",
                BenchmarkDisplayName = hostile,
            };

            var args = BenchmarkManager.BuildArgList(settings);

            Assert.DoesNotContain("--upload-url", args);
            int idx = args.IndexOf("--display-name");
            Assert.True(idx >= 0);
            Assert.Equal(hostile.Trim(), args[idx + 1]);
        }
    }
}
