class App {
  run() {
    return format("go");
  }
}

function format(s) {
  return s + "!";
}

const boot = () => new App().run();
