import CommandPalette from "../components/CommandPalette";
import FX from "../components/FX";
import Header from "../components/Header";
import Hero from "../components/hero/Hero";
import AgentSection from "../components/sections/AgentSection";
import Benchmarks from "../components/sections/Benchmarks";
import Developers from "../components/sections/Developers";
import Features from "../components/sections/Features";
import FinalCta from "../components/sections/FinalCta";
import Footer from "../components/sections/Footer";
import MakeItYours from "../components/sections/MakeItYours";
import Mobile from "../components/sections/Mobile";
import Privacy from "../components/sections/Privacy";
import Strip from "../components/sections/Strip";
import Sync from "../components/sections/Sync";
import WhatsNew from "../components/sections/WhatsNew";

export default function Page() {
  return (
    <>
      <a className="skip-link" href="#main-content">
        Skip to content
      </a>
      <Header />
      <main id="main-content">
        <Hero />
        <Strip />
        <AgentSection />
        <MakeItYours />
        <Sync />
        <Features />
        <Privacy />
        <Benchmarks />
        <Mobile />
        <Developers />
        <WhatsNew />
        <FinalCta />
      </main>
      <Footer />
      <CommandPalette />
      <FX />
    </>
  );
}
