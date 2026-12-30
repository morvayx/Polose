# Read a loop

Start with the method in [Parcel.java](../examples/Parcel.java)

```java
static int stamps(int cents) {
    int count = 0;
    while (cents > 0) {
        count++;
        cents -= 75;
    }
    return count;
}
```

Compile with debug information so Polose can show source lines

```sh
javac -g -d examples examples/Parcel.java
polose examples/Parcel.class --method stamps --stdout
```

The JVM evaluates this method using local slots and an operand stack
Slot 0 stores `cents` and slot 1 stores `count`

| offset | instruction | effect |
| --- | --- | --- |
| 0 | `iconst_0` | push zero |
| 1 | `istore_1` | pop zero into count |
| 2 | `iload_0` | push cents |
| 3 | `ifle 15` | pop the value and jump if it is at most zero |
| 6 | `iinc 1, 1` | increment count |
| 9 | `iinc 0, -75` | subtract 75 from cents |
| 12 | `goto 2` | repeat the condition |
| 15 | `iload_1` | push count |
| 16 | `ireturn` | return the popped integer |

## Blocks

A block begins at entry or a branch target or after a control transfer
Polose names each block after its first byte offset
`B0002` therefore begins at byte offset 2
The `otherwise` edge follows an untaken conditional branch

```text
B0000
  next → B0002
B0002
  ifle → B0015
  otherwise → B0006
B0006
  goto → B0002
B0015
  ireturn
```

## Switches

```sh
polose examples/Parcel.class --method route --stdout
```

The `tableswitch` instruction maps integer keys to bytecode offsets
The default edge handles every key absent from the table
The displayed keys are values and the `B` names are block offsets
They can have the same number while meaning different things

## Source lines

`line 25` comes from the class file line number table
Several instructions can map to one source line
Without that table Polose still displays offsets and edges
Compiler versions can produce different offsets for equivalent Java

## Boundaries

Changing indentation cannot repair an incorrect decompiler result
Keep the original file for comparison and use `javac` when the input is complete Java

The bytecode listing uses `javap` output
It is a reading aid without stack type simulation or class verification
