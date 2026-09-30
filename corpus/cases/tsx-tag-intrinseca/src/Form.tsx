function button(): string {
  return 'not a component';
}

function input(): string {
  return button();
}

export function Form() {
  return (
    <form>
      <input />
      <button type="submit">ok</button>
    </form>
  );
}
