// The benchmark data (content/benchmarks.json, written by scripts/benchmarks.py) and how its numbers are shown.
// Sid's score is the best result per task; it is always shown with the number of tasks judged.

import data from "../content/benchmarks.json";

export const benchmarks = data;
export type Board = (typeof data.boards)[number];

/** Odysseys 2 is a mean rubric score; the others are shares of tasks. */
export const unit = (board: Board) => (board.id === "odysseys2" ? "" : "%");

export const percent = (board: Board, score: number) => `${score}${unit(board)}`;
export const duration = (seconds: number) => (seconds < 600 ? `${(seconds / 60).toFixed(1)} min` : `${Math.round(seconds / 60)} min`);
export const dollars = (value: number) => `$${value.toFixed(value < 0.1 ? 3 : 2)}`;

export const board = (id: string) => data.boards.find((b) => b.id === id)!;
export const voyager = board("webvoyager");
export const voyagerRun = voyager.sid!;
