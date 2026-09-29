// sanitize é uma função global fornecida pelo ambiente de execução
export function clean(input: string): string {
  return sanitize(input);
}
