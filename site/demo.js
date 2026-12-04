// The hero's demo video: muted and on a loop, it plays by itself unless reduced motion is asked for, and its button pauses or plays it,
// so motion that runs longer than five seconds can be stopped (WCAG 2.2.2). Without this script the video still plays and the button stays hidden.

const video = document.getElementById("demo-video");
const toggle = document.getElementById("demo-toggle");

if (video && toggle) {
  const label = () => {
    toggle.textContent = video.paused ? "Play" : "Pause";
  };
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const settle = () => {
    if (!still.matches) return;
    video.removeAttribute("autoplay");
    video.pause();
  };
  settle();
  still.addEventListener("change", settle);
  video.addEventListener("play", label);
  video.addEventListener("pause", label);
  toggle.addEventListener("click", () => {
    if (video.paused) video.play();
    else video.pause();
  });
  label();
  toggle.hidden = false;
}
