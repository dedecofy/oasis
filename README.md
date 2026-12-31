<p align="center">
  <img src="docs/banner.png" alt="Oásis" width="100%">
</p>

<p align="center">
  <a href="#instalação">Instalação</a> ·
  <a href="#recursos">Recursos</a> ·
  <a href="#compilar">Compilar</a> ·
  <a href="#problemas-conhecidos">Problemas conhecidos</a>
</p>

## Sobre

O Oásis é um monitor de desempenho para Windows e Linux, escrito em Rust. Ele mostra uso, temperatura, FPS, rede e consumo do computador em uma ilha no topo da tela e em uma janela com os detalhes.

A ilha fica quase escondida na borda. Um clique mostra os números e outro abre o painel. Se for puxada para longe da borda, ela se solta e vira uma overlay.

<p align="center">
  <img src="docs/abrir.png" alt="A ilha abrindo e fechando" width="720">
</p>

## Recursos

- Processador, placa de vídeo, memória, armazenamento e rede em tempo real
- FPS, 1% low e frametime nos jogos, com histórico das partidas
- Consumo estimado em watts e custo na conta de luz
- Player com capa, tempo da música e controle de volume
- Avisos de temperatura, memória, rede e jogo aberto
- Liberação de memória e limpeza de arquivos temporários
- Temas, materiais, opacidade, tamanhos e animações configuráveis

### Ilha

Arraste para soltar da borda. Ela pode ficar no topo, nas laterais ou flutuando.

<p align="center">
  <img src="docs/soltar.png" alt="A ilha se soltando da borda" width="720">
</p>

O painel aberto tem quatro abas:

<p align="center">
  <img src="docs/painel.png" alt="Abas Resumo, Jogo, Mídia e Ações" width="100%">
</p>

Solta, a overlay tem quatro formatos:

<p align="center">
  <img src="docs/formatos.png" alt="Formatos pílula, barra, lista e gráfico" width="100%">
</p>

Quando a música muda, a ilha mostra a capa e o tempo:

<p align="center">
  <img src="docs/musica.png" alt="Aviso de música" width="720">
</p>

### Janela

| Painel | Desempenho |
| --- | --- |
| <img src="docs/tela-painel.png" alt="Painel"> | <img src="docs/tela-desempenho.png" alt="Desempenho"> |
| **Otimização** | **Energia** |
| <img src="docs/tela-otimizacao.png" alt="Otimização"> | <img src="docs/tela-energia.png" alt="Energia"> |
| **Ilha** | **Tema claro** |
| <img src="docs/tela-ilha.png" alt="Configuração da ilha"> | <img src="docs/tela-clara.png" alt="Tema claro"> |

## Instalação

Os arquivos ficam na página de [Releases](../../releases).

| Sistema | Arquivo |
| --- | --- |
| Windows 10 e 11 | `Oasis-Setup.exe` |
| Ubuntu, Debian e Mint | `oasis_1.0.0_amd64.deb` |
| Fedora, Arch, CachyOS, openSUSE e outras | `oasis-1.0.0-linux-x86_64.tar.gz` |

### Windows

Abra o `Oasis-Setup.exe`. O executável não é assinado, então o SmartScreen pode avisar: clique em **Mais informações** e depois em **Executar assim mesmo**.

O FPS no Windows precisa de permissão de administrador.

### Debian, Ubuntu e Mint

```sh
sudo apt install ./oasis_1.0.0_amd64.deb
```

### Outras distribuições

```sh
tar xzf oasis-1.0.0-linux-x86_64.tar.gz
cd oasis-1.0.0-linux-x86_64
./instalar.sh
```

Não precisa de senha. Para remover: `~/.local/bin/oasis --uninstall`.

É preciso ter glibc 2.34 ou mais nova (Ubuntu 22.04, Debian 12, Fedora 35 em diante).

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+Shift+G` | Mostra ou esconde a ilha |
| `Ctrl+Shift+L` | Liga ou desliga o clique atravessando a ilha |

No Wayland os atalhos só funcionam com a janela do Oásis em uso.

## Compilar

É preciso ter o [Rust](https://rustup.rs) instalado.

No Linux, instale antes as bibliotecas (nomes do Ubuntu):

```sh
sudo apt install build-essential libx11-dev libxext-dev libxrandr-dev libcairo2-dev libpango1.0-dev libfontconfig-dev libglib2.0-dev
```

Depois:

```sh
cargo build --release
```

Para gerar o `.deb` e o `.tar.gz`:

```sh
bash empacotar/pacotes-linux.sh . target/release/oasis dist
```

## Problemas conhecidos

**FPS não aparece no Linux.** O Oásis não injeta nada nos jogos, então só consegue contar quadros de jogos que rodam pelo X11 ou XWayland. Em jogos rodando direto no Wayland, coloque nas opções de inicialização da Steam:

```
PROTON_ENABLE_WAYLAND=0 SDL_VIDEODRIVER=x11 %command%
```

Se ainda assim não aparecer, rode com o jogo aberto e em primeiro plano, e anexe o arquivo em uma [issue](../../issues):

```sh
~/.local/bin/oasis --fps-test 30 ~/oasis-fps.txt
```

(no `.deb`, use `oasis` no lugar de `~/.local/bin/oasis`)

**GNOME sem ícone na bandeja.** Instale a extensão AppIndicator (o Ubuntu já vem com ela).

**Watts do processador com `~`.** O sistema não deixou ler o sensor, então o valor é uma estimativa.

**Onde foi testado.** Windows 11 e Ubuntu 22.04. Relatos de outras distribuições e placas são bem-vindos.

## Licença

O código está sob a [licença MIT](LICENSE). Os ícones e a fonte mantêm as licenças deles, listadas abaixo.

## Créditos

- Ícones: [Solar Icon Set](https://www.figma.com/community/file/1166831539721848736), de 480 Design e R4IN80W, sob [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)
- Fonte: [Inter](https://github.com/rsms/inter), sob a SIL Open Font License

Produzido por **Dedecofy**.
