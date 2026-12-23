using HotCPU;
using Xunit;

namespace HotCPU.Tests
{
    public class AppVersionTests
    {
        [Theory]
        [InlineData("1.13.0.0", "1.13")]
        [InlineData("1.13.1.0", "1.13.1")]
        [InlineData("1.0.12.0", "1.0.12")]
        [InlineData("2.0.0.3", "2.0.0.3")]
        public void Format_DropsTrailingZeros(string version, string expected)
        {
            Assert.Equal(expected, AppVersion.Format(new System.Version(version)));
        }
    }
}
