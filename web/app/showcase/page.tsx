// The Sid window running an errand the visitor picks, then each errand told step by step.

import type { Metadata } from "next";
import JsonLd from "../../components/site/JsonLd";
import { ERRANDS, ERRAND_KEYS, type ErrandKey } from "../../components/sidwindow/missions";
import SidShow from "../../components/sidwindow/SidShow";
import { breadcrumbs, pageMeta } from "../../lib/seo";
import "../../components/sidwindow/css/showcase.css";

export const metadata: Metadata = pageMeta({
  title: "Watch an AI browser agent run real errands",
  description: "Sid books a meeting, compares three campaigns, plans a trip and fills a form: what was asked, every step, and where it stopped to check with you.",
  path: "/showcase/",
});

const TOLD: Record<ErrandKey, { title: string; steps: string[]; stops: string }> = {
  meet: {
    title: "Book a meeting",
    steps: [
      "Ticks both colleagues’ calendars and finds 10:00 on Thursday free for all three.",
      "Fills in the title, the guests and the agenda.",
      "Before pressing Save, which sends the invite, it asks your permission.",
      "Saves, then opens the event again to check that both guests are on it.",
    ],
    stops: "Stopped once: before the click that sends the invite.",
  },
  research: {
    title: "Compare three campaigns",
    steps: [
      "Searches and finds the three campaign pages.",
      "Reads Velora: night films on social video, for new buyers.",
      "Reads Pacewell: trail creators with sign-up codes.",
      "Reads Brisa: search ads and 15% off a first order.",
      "Builds a table in a spreadsheet, a brand a row.",
    ],
    stops: "No questions asked: reading, and writing its own table, needs no permission.",
  },
  trip: {
    title: "Plan a trip for two",
    steps: [
      "Sets the search to two travelers and refundable fares.",
      "Picks a room in Tokyo that is free to cancel.",
      "Adds a dawn walk in Kyoto, a dinner in Paris and a New Year’s Eve cruise.",
      "Puts ten days in order with their prices.",
      "Leaves the checkout filled in and does not book.",
    ],
    stops: "The plan is Sid’s. Booking and paying stay with you.",
  },
  form: {
    title: "Fill a form from your files",
    steps: [
      "Reads one quote in an email thread and one on page 2 of a PDF.",
      "Attaches the lower PDF to the vendor request.",
      "Types the total, and answers with where each number came from.",
    ],
    stops: "You did not ask it to submit, so it did not.",
  },
};

export default function ShowcasePage() {
  return (
    <main id="main-content" className="sc">
      <header className="sc-head">
        <h1>Showcase</h1>
        <p>What was asked, what Sid did, and where it stopped to check with you. The window is drawn to the app’s own measures; the sites, people and brands in it are made up.</p>
      </header>

      <section className="sc-stage" aria-label="Sid at work">
        <SidShow picker />
      </section>

      {ERRAND_KEYS.map((key) => (
        <section key={key} className="sc-errand" aria-labelledby={`errand-${key}`}>
          <h2 id={`errand-${key}`}>{TOLD[key].title}</h2>
          <blockquote>“{ERRANDS[key].ask}”</blockquote>
          <ol>
            {TOLD[key].steps.map((step) => (
              <li key={step}>{step}</li>
            ))}
          </ol>
          <p>{TOLD[key].stops}</p>
        </section>
      ))}

      <JsonLd data={breadcrumbs([["Showcase", "/showcase/"]])} />
    </main>
  );
}
