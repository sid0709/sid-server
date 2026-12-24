import type { Metadata } from "next";
import JsonLd from "../components/site/JsonLd";
import downloads from "../content/downloads.json";
import { application } from "../lib/seo";
import { Hero, Showcase, Harness, Controls, Download } from "../components/landing/Sections";
import Comparison from "../components/landing/Comparison";
import Benchmarks from "../components/landing/Benchmarks";
import "./styles/landing.css";

export const metadata: Metadata = { alternates: { canonical: "/" } };

export default function Page() {
  return <main id="main-content" className="landing">
    <Hero/>
    <Showcase/>
    <Harness/>
    <Controls/>
    <Comparison/>
    <Benchmarks/>
    <Download/>
    <noscript><style>{".landing #harness{height:auto;min-height:0}.landing .pin{height:auto;position:relative}.landing #lesson [hidden]{display:block;margin-block:12px}.landing .hints,.landing #steps{display:none!important}"}</style></noscript>
    <JsonLd data={application({ mac: downloads.mac.version, windows: downloads.windows.version })}/>
  </main>;
}
